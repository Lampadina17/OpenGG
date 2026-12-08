//! Explicit activation requests UAC; an already elevated process can also start
//! the helper. Libre 0.9.6 uses a separately installed PawnIO driver. Samples read a per-user pipe,
//! without requesting elevation or changing Windows security settings.

use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::ptr;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use sha2::{Digest, Sha256};
use windows_sys::Win32::Foundation::{
    ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, ERROR_SUCCESS, GENERIC_READ, LocalFree,
};
use windows_sys::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows_sys::Win32::Security::{GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_REPARSE_POINT, SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT,
};
use windows_sys::Win32::System::Pipes::PeekNamedPipe;
use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RRF_SUBKEY_WOW6464KEY, RegGetValueW};
use windows_sys::Win32::System::Threading::{CREATE_NO_WINDOW, GetCurrentProcess, OpenProcessToken};
use windows_sys::Win32::UI::Shell::{IsUserAnAdmin, ShellExecuteW};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;

include!(concat!(env!("OUT_DIR"), "/cpu_sensor_bundle.rs"));

#[path = "task.rs"]
mod task;
pub use task::{SensorTask, cpu_sensor_task_command, sensor_task, set_sensor_task};

const MAX_FRAME: usize = 128 * 1024;
const PAWNIO_SETUP_MESSAGE: &str =
    "Download and manually install the latest version of PawnIO from https://pawnio.eu/, then try again.";

pub struct CpuProbe {
    sid: Option<String>,
    pipe: Option<File>,
    pending: Vec<u8>,
    value: Option<f32>,
    status: String,
    detail: String,
    last_frame: Option<Instant>,
    next_connect: Instant,
    next_start: Instant,
}

impl CpuProbe {
    pub fn new() -> Self {
        let sid = current_user_sid();
        let detail = sid
            .as_ref()
            .err()
            .map(ToString::to_string)
            .unwrap_or_else(|| "Enable CPU sensors to start the bundled LibreHardwareMonitor helper.".to_string());
        Self {
            sid: sid.ok(),
            pipe: None,
            pending: Vec::new(),
            value: None,
            status: "helper_unavailable".to_string(),
            detail,
            last_frame: None,
            next_connect: Instant::now(),
            next_start: Instant::now(),
        }
    }

    pub fn temperature_c(&mut self) -> Option<f32> {
        if self.pipe.is_none() && Instant::now() >= self.next_connect {
            self.next_connect = Instant::now() + Duration::from_secs(2);
            if let Some(sid) = &self.sid {
                match open_pipe(&pipe_name(sid)) {
                    Ok(pipe) => {
                        self.pipe = Some(pipe);
                        self.pending.clear();
                    }
                    Err(_) if Instant::now() >= self.next_start => {
                        self.next_start = Instant::now() + Duration::from_secs(30);
                        // An already elevated daemon needs no additional UAC prompt. Otherwise the scheduled task
                        // the user allowed once starts it, without a prompt. Nothing else launches an elevated
                        // process here.
                        // SAFETY: IsUserAnAdmin has no arguments or memory preconditions.
                        let started = if unsafe { IsUserAnAdmin() } != 0 {
                            start_helper(sid, false).map(|()| true)
                        } else {
                            task::run_sensor_task()
                        };
                        if let Err(error) = started {
                            self.detail = error;
                        }
                    }
                    Err(_) => {}
                }
            }
        }
        if let Err(error) = self.read_available() {
            self.pipe = None;
            self.pending.clear();
            self.value = None;
            // Failed setup helpers exit after publishing their diagnostic. Keep actionable
            // PawnIO/UAC errors until another helper frame replaces them, not just for three seconds.
            if !matches!(
                self.status.as_str(),
                "driver_unavailable" | "administrator_required" | "sensor_error"
            ) {
                self.status = "helper_unavailable".to_string();
                self.detail = error.to_string();
            }
        }
        if self
            .last_frame
            .is_none_or(|time| time.elapsed() > Duration::from_secs(3))
        {
            self.value = None;
            if self.status == "ready" {
                self.status = "helper_unavailable".to_string();
                self.detail = "CPU sensor helper stopped responding.".to_string();
            }
        }
        self.value
    }

    pub fn setup_needed(&self) -> bool {
        !matches!(self.status.as_str(), "ready" | "no_sensor" | "starting")
    }

    pub fn diagnostic(&self) -> &str {
        &self.detail
    }

    pub fn status(&self) -> &str {
        &self.status
    }

    fn read_available(&mut self) -> std::io::Result<()> {
        let Some(pipe) = &mut self.pipe else {
            return Ok(());
        };
        let mut total = 0;
        loop {
            let mut available = 0;
            // SAFETY: pipe is an owned, live named-pipe handle. Only this probe reads it;
            // available points to writable u32 storage; all unused output pointers are null.
            if unsafe {
                PeekNamedPipe(
                    pipe.as_raw_handle(),
                    ptr::null_mut(),
                    0,
                    ptr::null_mut(),
                    &mut available,
                    ptr::null_mut(),
                )
            } == 0
            {
                return Err(std::io::Error::last_os_error());
            }
            if available == 0 {
                break;
            }
            let mut buffer = [0; 8192];
            let length = buffer.len().min(available as usize);
            // No other reader can consume the bytes reported above, so this read does not wait.
            let count = pipe.read(&mut buffer[..length])?;
            if count == 0 {
                return Err(std::io::Error::other("CPU sensor helper disconnected"));
            }
            total += count;
            if total > MAX_FRAME || self.pending.len() + count > MAX_FRAME {
                return Err(std::io::Error::other("CPU sensor frame too large"));
            }
            self.pending.extend_from_slice(&buffer[..count]);
        }
        if let Some(end) = self.pending.iter().rposition(|byte| *byte == b'\n') {
            let now_ms = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(std::io::Error::other)?
                .as_millis() as u64;
            for line in self.pending[..end].split(|byte| *byte == b'\n') {
                let reading = super::parse_frame(line, now_ms).map_err(std::io::Error::other)?;
                self.value = reading.value;
                self.status = reading.status;
                self.detail = reading.detail;
                self.last_frame = Some(Instant::now());
            }
            self.pending.drain(..=end);
        }
        Ok(())
    }
}

fn pipe_name(sid: &str) -> String {
    let hash = format!("{:x}", Sha256::digest(sid.as_bytes()));
    format!("opengg-cpu-096-{}", &hash[..24])
}

fn open_pipe(name: &str) -> std::io::Result<File> {
    OpenOptions::new().access_mode(GENERIC_READ)
        // Limit server impersonation even if a same-user process spoofs the sensor pipe.
        .custom_flags(SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION)
        .open(format!(r"\\.\pipe\{name}"))
}

/// Explicit consent only: called by the GUI's Enable CPU sensors action.
pub fn enable_cpu_sensors() -> Result<(), String> {
    start_helper(&current_user_sid().map_err(|error| error.to_string())?, true)
}

fn start_helper(sid: &str, elevate: bool) -> Result<(), String> {
    // A missing prerequisite must be reported in the Tauri page before any helper process or UAC.
    check_pawnio_installation()?;
    let helper = prepare_bundle().map_err(|error| error.to_string())?;
    let directory = helper.parent().ok_or("Sensor helper directory is unavailable")?;
    let name = pipe_name(sid);
    if !elevate {
        let child = std::process::Command::new(&helper)
            .current_dir(directory)
            .args(["--serve", &name, sid])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|error| error.to_string())?;
        // The helper exits after its last clients disconnect; closing a Windows child
        // handle here neither kills the shared helper nor leaves a zombie process.
        drop(child);
        return Ok(());
    }
    let executable: Vec<u16> = helper.as_os_str().encode_wide().chain(Some(0)).collect();
    let operation: Vec<u16> = "runas".encode_utf16().chain(Some(0)).collect();
    let directory: Vec<u16> = directory.as_os_str().encode_wide().chain(Some(0)).collect();
    // Both arguments are generated identifiers, never user-supplied paths or shell input.
    let parameters: Vec<u16> = format!("--serve {name} {sid}").encode_utf16().chain(Some(0)).collect();
    // SAFETY: all string buffers are NUL-terminated and live for the call; null
    // requests no owner window. The helper's own directory is used, not the caller's CWD.
    // ShellExecute owns its returned instance.
    let result = unsafe {
        ShellExecuteW(
            ptr::null_mut(),
            operation.as_ptr(),
            executable.as_ptr(),
            parameters.as_ptr(),
            directory.as_ptr(),
            SW_HIDE,
        )
    };
    if result as isize <= 32 {
        return Err("CPU sensor activation was cancelled or Windows could not start the helper.".to_string());
    }
    Ok(())
}

fn check_pawnio_installation() -> Result<(), String> {
    let version = read_pawnio_version()
        .map_err(|error| format!("Could not verify the PawnIO installation: {error}. {PAWNIO_SETUP_MESSAGE}"))?;
    require_pawnio_version(version.as_deref())
}

fn read_pawnio_version() -> std::io::Result<Option<String>> {
    read_hklm_string(
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\PawnIO",
        "DisplayVersion",
    )
}

/// A text value under HKLM (64-bit view), which only administrators change; `None` when it is not there.
fn read_hklm_string(key: &str, value: &str) -> std::io::Result<Option<String>> {
    let key: Vec<u16> = key.encode_utf16().chain(Some(0)).collect();
    let value: Vec<u16> = value.encode_utf16().chain(Some(0)).collect();
    let mut buffer = [0_u16; 1024];
    let mut bytes = std::mem::size_of_val(&buffer) as u32;
    // SAFETY: HKLM is a predefined live key. Both names are NUL-terminated and live;
    // buffer has bytes writable capacity. Only REG_SZ is accepted, in the 64-bit view
    // used by the x86-64 LibreHardwareMonitor helper. This call only reads metadata.
    let result = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ | RRF_SUBKEY_WOW6464KEY,
            ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    if matches!(result, ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND) {
        return Ok(None);
    }
    if result != ERROR_SUCCESS {
        return Err(std::io::Error::from_raw_os_error(result as i32));
    }
    if bytes < 2 || !bytes.is_multiple_of(2) || bytes as usize > std::mem::size_of_val(&buffer) {
        return Err(std::io::Error::other("Invalid registry value"));
    }
    let units = &buffer[..bytes as usize / 2];
    if units.last() != Some(&0) {
        return Err(std::io::Error::other("Unterminated registry value"));
    }
    String::from_utf16(&units[..units.len() - 1])
        .map(Some)
        .map_err(std::io::Error::other)
}

fn require_pawnio_version(version: Option<&str>) -> Result<(), String> {
    if let Some(version) = version
        && let Ok(parts) = version.split('.').map(str::parse::<u32>).collect::<Result<Vec<_>, _>>()
        && (2..=4).contains(&parts.len())
        && parts[0] >= 2
    {
        return Ok(());
    }
    Err(PAWNIO_SETUP_MESSAGE.to_string())
}

fn prepare_bundle() -> std::io::Result<PathBuf> {
    let mut hash = Sha256::new();
    for (name, bytes) in SENSOR_FILES {
        hash.update(name.as_bytes());
        hash.update(bytes);
    }
    let version = format!("{:x}", hash.finalize());
    let base = directories::BaseDirs::new()
        .ok_or_else(|| std::io::Error::other("Local application directory is unavailable"))?;
    let directory = base.cache_dir().join("OpenGG").join("cpu-sensors").join(&version[..16]);
    std::fs::create_dir_all(&directory)?;
    if std::fs::symlink_metadata(&directory)?.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(std::io::Error::other("Refusing a redirected sensor helper directory"));
    }
    for (name, bytes) in SENSOR_FILES {
        let path = directory.join(name);
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => file.write_all(bytes)?,
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
        let metadata = std::fs::symlink_metadata(&path)?;
        if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 || metadata.len() != bytes.len() as u64 {
            return Err(std::io::Error::other("Sensor helper integrity check failed"));
        }
        if Sha256::digest(std::fs::read(&path)?) != Sha256::digest(bytes) {
            return Err(std::io::Error::other("Sensor helper integrity check failed"));
        }
    }
    Ok(directory.join("opengg-cpu-sensors.exe"))
}

fn current_user_sid() -> std::io::Result<String> {
    let mut token = ptr::null_mut();
    // SAFETY: the current-process pseudo handle is valid; token is writable output
    // and TOKEN_QUERY grants only read access to this process's own identity.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: OpenProcessToken returned a newly owned valid handle, transferred exactly once.
    let token = unsafe { OwnedHandle::from_raw_handle(token) };
    let mut length = 0;
    // SAFETY: null/zero requests the required buffer size; length is writable.
    let sized = unsafe { GetTokenInformation(token.as_raw_handle(), TokenUser, ptr::null_mut(), 0, &mut length) };
    if sized != 0 || length == 0 || length > 65536 {
        return Err(std::io::Error::other("Invalid token identity size"));
    }
    let mut buffer = vec![TOKEN_USER::default(); (length as usize).div_ceil(std::mem::size_of::<TOKEN_USER>())];
    // SAFETY: the TOKEN_USER allocation has correct alignment, at least length
    // writable bytes, and remains live until the SID has been converted below.
    if unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            buffer.as_mut_ptr().cast(),
            length,
            &mut length,
        )
    } == 0
    {
        return Err(std::io::Error::last_os_error());
    }
    let user = buffer
        .first()
        .ok_or_else(|| std::io::Error::other("Missing token identity"))?;
    let mut text = ptr::null_mut();
    // SAFETY: User.Sid points into the live validated token buffer; text is writable.
    if unsafe { ConvertSidToStringSidW(user.User.Sid, &mut text) } == 0 || text.is_null() {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: the API returns an allocated NUL-terminated UTF-16 SID string.
    let result = unsafe {
        let mut length = 0;
        while *text.add(length) != 0 {
            length += 1;
        }
        String::from_utf16(std::slice::from_raw_parts(text, length)).map_err(std::io::Error::other)
    };
    // SAFETY: ConvertSidToStringSidW allocates with LocalAlloc; this is the sole
    // free and no access to the string occurs after it.
    if !unsafe { LocalFree(text.cast()) }.is_null() {
        tracing::warn!("Could not release the token identity string");
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_or_incompatible_pawnio_returns_the_inline_setup_message() {
        for version in [
            None,
            Some(""),
            Some("1.9.9"),
            Some("2"),
            Some("2.invalid"),
            Some("2.0.0.0.1"),
        ] {
            assert_eq!(require_pawnio_version(version).unwrap_err(), PAWNIO_SETUP_MESSAGE);
        }
        for version in ["2.0", "2.2.0.0", "10.0"] {
            assert!(require_pawnio_version(Some(version)).is_ok());
        }
    }

    #[test]
    fn pawnio_installation_check_only_reads_system_metadata() {
        if let Err(error) = check_pawnio_installation() {
            assert!(error.contains(PAWNIO_SETUP_MESSAGE));
        }
    }

    #[test]
    fn bundled_helper_and_pipe_identity_self_test_without_loading_sensors() {
        let helper = prepare_bundle().unwrap();
        let result = std::process::Command::new(helper)
            .arg("--self-test")
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .unwrap();
        assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
        let response: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
        assert_eq!(response["status"], "self_test_ok");
        assert_eq!(response["library"], "0.9.6.0");
        assert_eq!(response["pipe"], pipe_name("S-1-5-21-1-2-3-1001"));
        assert_eq!(response["host"], "rust-clr");
        assert_eq!(response["driver"], "PawnIO");
        assert!(current_user_sid().unwrap().starts_with("S-1-"));
        assert!(SENSOR_FILES.iter().all(|(name, _)| {
            let name = name.to_ascii_lowercase();
            !name.contains("winring0") && !name.contains("pawnio_setup") && !name.ends_with(".sys")
        }));
        assert!(
            SENSOR_FILES
                .iter()
                .any(|(name, _)| *name == "LibreHardwareMonitor-THIRD-PARTY-NOTICES.txt")
        );
    }

    #[test]
    fn pipe_samples_are_nonblocking_and_expire_without_a_driver_or_elevation() {
        use windows_sys::Win32::Foundation::{ERROR_PIPE_CONNECTED, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::Storage::FileSystem::PIPE_ACCESS_OUTBOUND;
        use windows_sys::Win32::System::Pipes::{
            ConnectNamedPipe, CreateNamedPipeW, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
        };
        let name = format!(
            "opengg-test-cpu-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        );
        let wide: Vec<u16> = format!(r"\\.\pipe\{name}").encode_utf16().chain(Some(0)).collect();
        // SAFETY: wide is NUL-terminated and live; one synchronous test-only outbound
        // pipe is created with default current-user security and no remote clients.
        let handle = unsafe {
            CreateNamedPipeW(
                wide.as_ptr(),
                PIPE_ACCESS_OUTBOUND,
                PIPE_TYPE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                8192,
                0,
                0,
                ptr::null(),
            )
        };
        assert_ne!(handle, INVALID_HANDLE_VALUE);
        // SAFETY: a newly created valid pipe handle is transferred to a sole File owner.
        let mut server = unsafe { File::from_raw_handle(handle) };
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        let writer =
            std::thread::spawn(move || {
                // SAFETY: server owns a live synchronous pipe, no OVERLAPPED storage is required.
                if unsafe { ConnectNamedPipe(server.as_raw_handle(), ptr::null_mut()) } == 0 {
                    assert_eq!(
                        std::io::Error::last_os_error().raw_os_error(),
                        Some(ERROR_PIPE_CONNECTED as i32)
                    );
                }
                let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64;
                writeln!(server, "{}", serde_json::json!({
                "protocol": 1, "timestamp_ms": now, "status": "ready", "detail": "",
                "Children": [{"SensorId": "/amdcpu/0/temperature/0", "Text": "Core (Tctl/Tdie)", "RawValue": 62.5}]
            })).unwrap();
                ready_tx.send(()).unwrap();
                done_rx.recv_timeout(Duration::from_secs(5)).unwrap();
            });
        let mut probe = CpuProbe::new();
        probe.pipe = Some(open_pipe(&name).unwrap());
        ready_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(probe.temperature_c(), Some(62.5));
        assert!(!probe.setup_needed());
        let start = Instant::now();
        assert_eq!(probe.temperature_c(), Some(62.5));
        assert!(start.elapsed() < Duration::from_millis(200));
        probe.last_frame = Some(Instant::now() - Duration::from_secs(4));
        assert_eq!(probe.temperature_c(), None);
        assert!(probe.setup_needed());
        done_tx.send(()).unwrap();
        writer.join().unwrap();
        probe.status = "driver_unavailable".into();
        probe.detail = "PawnIO is not installed. Install it from https://pawnio.eu/.".into();
        assert_eq!(probe.temperature_c(), None);
        assert_eq!(probe.status(), "driver_unavailable");
        assert!(probe.diagnostic().contains("https://pawnio.eu/"));
    }
}
