//! Outbound-only, local named pipes. Slow clients are disconnected instead of blocking shutdown.

use anyhow::{Context, Result, anyhow, bail, ensure};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::Write;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, SyncSender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows::Win32::Foundation::{
    ERROR_NO_DATA, ERROR_PIPE_CONNECTED, ERROR_PIPE_LISTENING, HANDLE, HLOCAL, INVALID_HANDLE_VALUE, LocalFree,
    WAIT_ABANDONED, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, ConvertStringSidToSidW,
};
use windows::Win32::Security::{CheckTokenMembership, PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES};
use windows::Win32::Storage::FileSystem::PIPE_ACCESS_OUTBOUND;
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, PIPE_NOWAIT, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE,
};
use windows::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};
use windows::core::{BOOL, HRESULT, PCWSTR, PWSTR};

const MAX_CLIENTS: usize = 8;
const MAX_FRAME_BYTES: usize = 128 * 1024;
const SAMPLE_INTERVAL: Duration = Duration::from_secs(1);
const IDLE_TIMEOUT: Duration = Duration::from_secs(30);

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(Some(0)).collect()
}

struct LocalMemory(HLOCAL);

impl Drop for LocalMemory {
    fn drop(&mut self) {
        // SAFETY: only successful Convert* calls populate this owner with LocalAlloc memory.
        // No live Windows call or borrowed pointer remains when the allocation is released.
        let remaining = unsafe { LocalFree(Some(self.0)) };
        if !remaining.0.is_null() {
            eprintln!("Failed to release Windows security allocation");
        }
    }
}

pub fn canonical_sid(value: &str) -> Result<String> {
    ensure!(!value.contains('\0'), "SID contains a NUL character");
    let name = wide(value);
    let mut sid = PSID::default();
    // SAFETY: name is NUL-terminated; sid is writable output. The returned SID is locally allocated.
    unsafe { ConvertStringSidToSidW(PCWSTR(name.as_ptr()), &mut sid) }.context("Parse pipe owner SID")?;
    let _sid_memory = LocalMemory(HLOCAL(sid.0));
    let mut canonical = PWSTR::null();
    // SAFETY: sid remains allocated and valid; canonical is writable output for a new allocation.
    unsafe { ConvertSidToStringSidW(sid, &mut canonical) }?;
    let _text_memory = LocalMemory(HLOCAL(canonical.0.cast()));
    // SAFETY: ConvertSidToStringSidW returned a live NUL-terminated UTF-16 string.
    Ok(unsafe { canonical.to_string() }?)
}

pub fn pipe_name(sid: &str) -> String {
    let hash = format!("{:x}", Sha256::digest(sid.as_bytes()));
    format!("opengg-cpu-096-{}", &hash[..24])
}

pub fn is_administrator() -> Result<bool> {
    let name = wide("S-1-5-32-544");
    let mut sid = PSID::default();
    // SAFETY: the fixed administrators SID is NUL-terminated; the output allocation is owned below.
    unsafe { ConvertStringSidToSidW(PCWSTR(name.as_ptr()), &mut sid) }?;
    let _memory = LocalMemory(HLOCAL(sid.0));
    let mut member = BOOL::default();
    // SAFETY: null token selects the calling thread/process token, only membership is queried.
    // The administrator SID and the writable BOOL remain live throughout the call.
    unsafe { CheckTokenMembership(None, sid, &mut member) }?;
    Ok(member.as_bool())
}

pub struct Instance {
    handle: OwnedHandle,
    _thread: std::marker::PhantomData<std::rc::Rc<()>>,
}

impl Instance {
    pub fn acquire(pipe: &str) -> Result<Option<Self>> {
        let name = wide(&format!(r"Local\{pipe}"));
        // SAFETY: the local NUL-terminated name is live, default current-token ACLs are used,
        // and initial ownership is false so every successful owner follows the same wait path.
        let handle = unsafe { CreateMutexW(None, false, PCWSTR(name.as_ptr())) }?;
        // SAFETY: CreateMutexW returned a newly owned handle; ownership is transferred exactly once.
        let handle = unsafe { OwnedHandle::from_raw_handle(handle.0) };
        // SAFETY: handle owns a live mutex; the wait is bounded to five seconds.
        match unsafe { WaitForSingleObject(HANDLE(handle.as_raw_handle()), 5000) } {
            WAIT_OBJECT_0 | WAIT_ABANDONED => Ok(Some(Self {
                handle,
                _thread: std::marker::PhantomData,
            })),
            WAIT_TIMEOUT => Ok(None),
            _ => Err(std::io::Error::last_os_error()).context("Wait for CPU sensor helper instance"),
        }
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        // SAFETY: construction requires a successful mutex wait on this same thread; this
        // non-Send guard releases that ownership before its sole handle is closed.
        if let Err(error) = unsafe { ReleaseMutex(HANDLE(self.handle.as_raw_handle())) } {
            eprintln!("Release sensor helper mutex: {error}");
        }
    }
}

struct State {
    frame: String,
    clients: usize,
    last_client: Instant,
}

struct Shared {
    state: Mutex<State>,
    stopping: AtomicBool,
}

pub struct Server {
    shared: Arc<Shared>,
    worker: Option<JoinHandle<Result<()>>>,
}

impl Server {
    pub fn start(name: &str, sid: &str) -> Result<Self> {
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                frame: frame("starting", "Starting CPU sensors.", vec![])?,
                clients: 0,
                last_client: Instant::now(),
            }),
            stopping: AtomicBool::new(false),
        });
        let name = name.to_owned();
        let sid = canonical_sid(sid)?;
        // Unelevated runs only publish the UAC diagnostic. Their read-only owner ACE
        // deliberately cannot create additional instances while the first pipe is open.
        let max_clients = if is_administrator()? { MAX_CLIENTS } else { 1 };
        let background = Arc::clone(&shared);
        let (ready_tx, ready_rx) = mpsc::sync_channel(1);
        let worker = thread::Builder::new()
            .name("cpu-sensor-pipes".into())
            .spawn(move || serve_pipes(&name, &sid, max_clients, &background, ready_tx))
            .context("Start CPU sensor pipe thread")?;
        let mut server = Self {
            shared,
            worker: Some(worker),
        };
        if let Err(error) = ready_rx.recv_timeout(Duration::from_secs(5)) {
            server.shared.stopping.store(true, Ordering::Release);
            if let Some(worker) = server.worker.take() {
                worker
                    .join()
                    .map_err(|_| anyhow!("CPU sensor pipe thread panicked"))??;
            }
            bail!("Initialize CPU sensor pipe server: {error}");
        }
        Ok(server)
    }

    pub fn publish(&self, status: &str, detail: &str, readings: Vec<Value>) -> Result<()> {
        let frame = frame(status, detail, readings)?;
        self.shared
            .state
            .lock()
            .map_err(|_| anyhow!("Sensor state lock was poisoned"))?
            .frame = frame;
        Ok(())
    }

    pub fn idle(&mut self) -> Result<bool> {
        if self.worker.as_ref().is_some_and(JoinHandle::is_finished) {
            if let Some(worker) = self.worker.take() {
                worker
                    .join()
                    .map_err(|_| anyhow!("CPU sensor pipe thread panicked"))??;
            }
            bail!("CPU sensor pipe server stopped");
        }
        let state = self
            .shared
            .state
            .lock()
            .map_err(|_| anyhow!("Sensor state lock was poisoned"))?;
        Ok(state.clients == 0 && state.last_client.elapsed() > IDLE_TIMEOUT)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.shared.stopping.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            match worker.join() {
                Ok(Ok(())) => {}
                Ok(Err(error)) => eprintln!("CPU sensor pipe server: {error:#}"),
                Err(_) => eprintln!("CPU sensor pipe thread panicked"),
            }
        }
    }
}

fn frame(status: &str, detail: &str, readings: Vec<Value>) -> Result<String> {
    let timestamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis();
    let mut result = serde_json::to_string(&json!({
        "protocol": 1,
        "timestamp_ms": timestamp,
        "status": status,
        "detail": detail,
        "Children": readings,
    }))?;
    result.push('\n');
    ensure!(
        result.len() <= MAX_FRAME_BYTES,
        "CPU sensor frame exceeds its byte limit"
    );
    Ok(result)
}

struct PipeSecurity {
    descriptor: LocalMemory,
}

impl PipeSecurity {
    fn new(sid: &str) -> Result<Self> {
        // Protected DACL: the designated user may only read telemetry. Administrators and
        // LocalSystem own the endpoint; there is no Everyone, network, or inherited grant.
        let sddl = wide(&format!("D:P(A;;GR;;;{sid})(A;;GA;;;BA)(A;;GA;;;SY)"));
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        // SAFETY: sid is canonical Windows output, so it cannot inject SDDL; the terminated
        // string is live and descriptor is writable output for a LocalAlloc allocation.
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(PCWSTR(sddl.as_ptr()), 1, &mut descriptor, None)
        }?;
        Ok(Self {
            descriptor: LocalMemory(HLOCAL(descriptor.0)),
        })
    }

    fn listen(&self, name: &str, max_clients: usize) -> Result<File> {
        let name = wide(&format!(r"\\.\pipe\{name}"));
        let security = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: self.descriptor.0.0,
            bInheritHandle: false.into(),
        };
        // SAFETY: name and descriptor stay live until Windows copies them. The endpoint is
        // outbound-only, non-inheritable and rejects remote clients. Nonblocking mode bounds
        // both connection polling and writes, so a stalled reader cannot hold the helper alive.
        let handle = unsafe {
            CreateNamedPipeW(
                PCWSTR(name.as_ptr()),
                PIPE_ACCESS_OUTBOUND,
                PIPE_TYPE_BYTE | PIPE_NOWAIT | PIPE_REJECT_REMOTE_CLIENTS,
                max_clients as u32,
                MAX_FRAME_BYTES as u32,
                0,
                0,
                Some(&security),
            )
        };
        ensure!(
            handle != INVALID_HANDLE_VALUE,
            "Create sensor pipe: {}",
            std::io::Error::last_os_error()
        );
        // SAFETY: the valid newly created pipe handle is transferred exactly once to File.
        Ok(unsafe { File::from_raw_handle(handle.0) })
    }
}

fn connected(pipe: &File) -> Result<bool> {
    // SAFETY: pipe owns a live non-overlapped, nonblocking server handle. No OVERLAPPED
    // storage is passed, and connection attempts return immediately.
    match unsafe { ConnectNamedPipe(HANDLE(pipe.as_raw_handle()), None) } {
        Ok(()) => Ok(false),
        Err(error) if error.code() == HRESULT::from_win32(ERROR_PIPE_CONNECTED.0) => Ok(true),
        Err(error) if error.code() == HRESULT::from_win32(ERROR_PIPE_LISTENING.0) => Ok(false),
        Err(error) => Err(error).context("Accept CPU sensor pipe client"),
    }
}

fn serve_pipes(name: &str, sid: &str, max_clients: usize, shared: &Shared, ready: SyncSender<()>) -> Result<()> {
    let security = PipeSecurity::new(sid)?;
    let mut pending = Some(security.listen(name, max_clients)?);
    ready.send(()).context("CPU sensor pipe caller stopped waiting")?;
    let mut clients: Vec<File> = Vec::new();
    let mut next_frame = Instant::now();
    while !shared.stopping.load(Ordering::Acquire) {
        if let Some(pipe) = &pending {
            match connected(pipe) {
                Ok(true) => {
                    if let Some(pipe) = pending.take() {
                        clients.push(pipe);
                    }
                }
                Ok(false) => {}
                Err(error)
                    if error
                        .downcast_ref::<windows::core::Error>()
                        .is_some_and(|error| error.code() == HRESULT::from_win32(ERROR_NO_DATA.0)) =>
                {
                    pending = None;
                }
                Err(error) => return Err(error),
            }
        }
        if Instant::now() >= next_frame {
            let frame = shared
                .state
                .lock()
                .map_err(|_| anyhow!("Sensor state lock was poisoned"))?
                .frame
                .clone();
            clients.retain_mut(|client| match client.write_all(frame.as_bytes()) {
                Ok(()) => true,
                Err(_) => false, // Disconnected or backpressured client; close its pipe instance.
            });
            next_frame = Instant::now() + SAMPLE_INTERVAL;
        }
        {
            let mut state = shared
                .state
                .lock()
                .map_err(|_| anyhow!("Sensor state lock was poisoned"))?;
            if state.clients > 0 || !clients.is_empty() {
                state.last_client = Instant::now();
            }
            state.clients = clients.len();
        }
        if pending.is_none() && clients.len() < max_clients {
            pending = Some(security.listen(name, max_clients)?);
        }
        thread::sleep(Duration::from_millis(100));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clr;
    use std::fs::OpenOptions;
    use std::io::Read;
    use windows::Win32::System::Pipes::PeekNamedPipe;

    fn current_sid() -> String {
        let apartment = clr::Apartment::new().unwrap();
        let runtime = clr::Runtime::new(&apartment).unwrap();
        let assembly = runtime.load("mscorlib").unwrap();
        let identity_type = clr::managed_type(&assembly, "System.Security.Principal.WindowsIdentity").unwrap();
        let sid_type = clr::managed_type(&assembly, "System.Security.Principal.SecurityIdentifier").unwrap();
        let identity = identity_type.static_method("GetCurrent", &[]).unwrap();
        let sid = identity_type.get("User", &identity).unwrap();
        let sid = clr::string(&sid_type.get("Value", &sid).unwrap()).unwrap();
        identity_type.method("Dispose", &identity, &[]).unwrap();
        sid
    }

    #[test]
    fn local_pipe_delivers_json_rejects_writes_and_stops_with_a_connected_client() {
        let name = format!("opengg-test-helper-{}", std::process::id());
        let server = Server::start(&name, &current_sid()).unwrap();
        server.publish("ready", "", vec![json!({"RawValue": 62.5})]).unwrap();
        let write_error = OpenOptions::new()
            .write(true)
            .open(format!(r"\\.\pipe\{name}"))
            .unwrap_err();
        assert_eq!(write_error.kind(), std::io::ErrorKind::PermissionDenied);
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut client = loop {
            if let Ok(client) = OpenOptions::new().read(true).open(format!(r"\\.\pipe\{name}")) {
                break client;
            }
            assert!(Instant::now() < deadline, "Pipe never became available");
            thread::sleep(Duration::from_millis(10));
        };
        let mut received = Vec::new();
        loop {
            let mut available = 0;
            // SAFETY: client owns a live pipe, available is writable and all unused outputs are null.
            unsafe {
                PeekNamedPipe(
                    HANDLE(client.as_raw_handle()),
                    None,
                    0,
                    None,
                    Some(&mut available),
                    None,
                )
            }
            .unwrap();
            if available > 0 {
                let mut buffer = vec![0; available as usize];
                client.read_exact(&mut buffer).unwrap();
                received.extend(buffer);
                if received.ends_with(b"\n") {
                    break;
                }
            }
            assert!(Instant::now() < deadline, "Pipe did not deliver a frame");
            thread::sleep(Duration::from_millis(10));
        }
        let value: Value = serde_json::from_slice(&received).unwrap();
        assert_eq!(value["status"], "ready");
        assert_eq!(value["Children"][0]["RawValue"], 62.5);
        let start = Instant::now();
        drop(server);
        assert!(
            start.elapsed() < Duration::from_secs(2),
            "A connected client blocked shutdown"
        );
    }

    #[test]
    fn sid_validation_and_pipe_hash_match_the_parent_protocol() {
        assert!(canonical_sid("not-a-sid").is_err());
        assert!(canonical_sid("S-1-1-0\0injected").is_err());
        assert_eq!(canonical_sid("S-1-5-21-1-2-3-1001").unwrap(), "S-1-5-21-1-2-3-1001");
        assert_eq!(
            pipe_name("S-1-5-21-1-2-3-1001"),
            "opengg-cpu-096-c169ebe52e9c0ba43200ce3a"
        );
    }

    #[test]
    fn frames_are_bounded_json_lines_with_current_protocol() {
        let frame = frame("ready", "", vec![json!({"RawValue": 62.5})]).unwrap();
        assert!(frame.ends_with('\n'));
        let value: Value = serde_json::from_str(&frame).unwrap();
        assert_eq!(value["protocol"], 1);
        assert_eq!(value["Children"][0]["RawValue"], 62.5);
        assert!(value["timestamp_ms"].as_u64().is_some());
        assert!(super::frame("sensor_error", &"x".repeat(MAX_FRAME_BYTES), vec![]).is_err());
    }
}
