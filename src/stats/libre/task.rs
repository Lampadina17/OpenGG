//! Start the CPU sensor helper without a UAC prompt, through a scheduled task.
//!
//! The helper needs administrator rights. Asking once, the user can let OpenGG register a Task Scheduler task
//! that runs the helper with the highest rights of their own account. The task has no trigger: OpenGG runs it on
//! demand (`schtasks /Run`) whenever the helper's pipe is missing, as the elevated daemon starts the helper itself.
//! A task with the highest rights runs whatever file it names, so the helper is copied first to a folder only
//! administrators can change, under Program Files; a copy in the user's own folders could be replaced by any
//! program of theirs and then run as administrator.
//!
//! The registration runs in an elevated copy of OpenGG (`opengg cpu-sensor-task install`), the one UAC prompt.

use std::fs::OpenOptions;
use std::io::Write;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::MetadataExt;
use std::os::windows::io::{FromRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};
use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
use windows_sys::Win32::System::Threading::{CREATE_NO_WINDOW, GetExitCodeProcess, INFINITE, WaitForSingleObject};
use windows_sys::Win32::UI::Shell::{
    IsUserAnAdmin, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;

use super::{SENSOR_FILES, check_pawnio_installation, current_user_sid, pipe_name, read_hklm_string};

/// The task's path in Task Scheduler.
const TASK: &str = r"\OpenGG\CPU sensors";

/// What the switch of the OLED page shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SensorTask {
    /// No task: the helper asks for UAC each time.
    Off,
    /// The task runs the helper of this OpenGG.
    On,
    /// The task is there, but for the helper of another OpenGG version: turning it on again updates it.
    Outdated,
}

/// The bundle's version: the folder its files are kept in.
fn version() -> String {
    let mut hash = Sha256::new();
    for (name, bytes) in SENSOR_FILES {
        hash.update(name.as_bytes());
        hash.update(bytes);
    }
    format!("{:x}", hash.finalize())[..16].to_string()
}

/// `Program Files\OpenGG\cpu-sensors`, read from the registry under HKLM (only administrators change it), not from
/// the environment (any program of the user can).
fn root() -> std::io::Result<PathBuf> {
    let program_files = read_hklm_string(r"SOFTWARE\Microsoft\Windows\CurrentVersion", "ProgramFilesDir")?
        .ok_or_else(|| std::io::Error::other("Program Files is unknown"))?;
    Ok(PathBuf::from(program_files).join("OpenGG").join("cpu-sensors"))
}

fn helper() -> std::io::Result<PathBuf> {
    Ok(root()?.join(version()).join("opengg-cpu-sensors.exe"))
}

fn schtasks() -> std::io::Result<PathBuf> {
    let system_root = read_hklm_string(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion", "SystemRoot")?
        .ok_or_else(|| std::io::Error::other("The Windows folder is unknown"))?;
    Ok(PathBuf::from(system_root).join("System32").join("schtasks.exe"))
}

fn run_schtasks(arguments: &[&std::ffi::OsStr]) -> std::io::Result<std::process::Output> {
    std::process::Command::new(schtasks()?)
        .args(arguments)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
}

/// Whether the task is there, and for this OpenGG's helper.
pub fn sensor_task() -> SensorTask {
    let registered =
        run_schtasks(&["/Query".as_ref(), "/TN".as_ref(), TASK.as_ref()]).is_ok_and(|output| output.status.success());
    if !registered {
        SensorTask::Off
    } else if helper().is_ok_and(|path| path.is_file()) {
        SensorTask::On
    } else {
        SensorTask::Outdated
    }
}

/// Start the helper through the task, without a prompt. Only when the task runs this OpenGG's helper: an older
/// helper may speak another protocol.
pub(super) fn run_sensor_task() -> Result<bool, String> {
    if !helper().is_ok_and(|path| path.is_file()) {
        return Ok(false);
    }
    let output = run_schtasks(&["/Run".as_ref(), "/TN".as_ref(), TASK.as_ref()]).map_err(|error| error.to_string())?;
    if !output.status.success() {
        return Err(
            "The CPU sensor task could not be started; turn \"Start CPU sensors automatically\" on again.".to_string(),
        );
    }
    Ok(true)
}

/// Turn the task on or off from the window: one UAC prompt, for an elevated copy of OpenGG that does it.
pub fn set_sensor_task(on: bool) -> Result<(), String> {
    let sid = current_user_sid().map_err(|error| error.to_string())?;
    if on {
        // Without PawnIO the helper reads nothing: say so before any prompt.
        check_pawnio_installation()?;
    }
    let action = if on { "install" } else { "remove" };
    // SAFETY: IsUserAnAdmin has no arguments or memory preconditions.
    if unsafe { IsUserAnAdmin() } != 0 {
        return if on { install(&sid) } else { remove() };
    }
    let exe = std::env::current_exe().map_err(|error| error.to_string())?;
    let code = run_elevated(&exe, &format!("cpu-sensor-task {action} --sid {sid}"))?;
    match code {
        0 => Ok(()),
        EXIT_OTHER_USER => Err(
            "Windows asked for another account. The task must belong to the account you are signed in \
                                with: sign in with an administrator account and try again."
                .to_string(),
        ),
        code => Err(format!("Windows could not {action} the CPU sensor task (code {code}).")),
    }
}

/// The elevated copy's exit code when the account that approved UAC is not the one signed in.
const EXIT_OTHER_USER: u32 = 3;

/// `opengg cpu-sensor-task`: what the elevated copy runs. `sid` is the account of the window that asked.
pub fn cpu_sensor_task_command(install_it: bool, sid: &str) -> Result<(), u8> {
    let own = current_user_sid().unwrap_or_default();
    if !valid_sid(sid) || own != sid {
        eprintln!("The task belongs to the account signed in; this one is {own}.");
        return Err(EXIT_OTHER_USER as u8);
    }
    let result = if install_it { install(sid) } else { remove() };
    result.map_err(|error| {
        eprintln!("{error}");
        1
    })
}

fn valid_sid(sid: &str) -> bool {
    sid.len() <= 184
        && sid.starts_with("S-1-")
        && sid[4..]
            .split('-')
            .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()))
}

/// Copy the helper to Program Files and register the task. Runs elevated.
fn install(sid: &str) -> Result<(), String> {
    // SAFETY: IsUserAnAdmin has no arguments or memory preconditions.
    if unsafe { IsUserAnAdmin() } == 0 {
        return Err("Registering the CPU sensor task needs administrator rights".to_string());
    }
    let root = root().map_err(|error| error.to_string())?;
    let directory = root.join(version());
    create_dir(&directory).map_err(|error| format!("Could not create {}: {error}", directory.display()))?;
    for (name, bytes) in SENSOR_FILES {
        let path = directory.join(name);
        write_checked(&path, bytes).map_err(|error| format!("Could not write {}: {error}", path.display()))?;
    }
    // Helpers of older versions are of no use any more.
    if let Ok(entries) = std::fs::read_dir(&root) {
        for entry in entries.flatten() {
            if entry.path() != directory {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
    }
    let xml_path = directory.join("task.xml");
    let xml = task_xml(
        sid,
        &directory.join("opengg-cpu-sensors.exe"),
        &directory,
        &pipe_name(sid),
    );
    let mut bytes = vec![0xFF, 0xFE];
    bytes.extend(xml.encode_utf16().flat_map(u16::to_le_bytes));
    std::fs::write(&xml_path, bytes).map_err(|error| error.to_string())?;
    let output = run_schtasks(&[
        "/Create".as_ref(),
        "/TN".as_ref(),
        TASK.as_ref(),
        "/XML".as_ref(),
        xml_path.as_os_str(),
        "/F".as_ref(),
    ]);
    let _ = std::fs::remove_file(&xml_path);
    let output = output.map_err(|error| error.to_string())?;
    if !output.status.success() {
        return Err(format!(
            "Task Scheduler refused the task: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(())
}

/// Delete the task and the helper copied for it. Runs elevated.
fn remove() -> Result<(), String> {
    let output = run_schtasks(&["/Delete".as_ref(), "/TN".as_ref(), TASK.as_ref(), "/F".as_ref()])
        .map_err(|error| error.to_string())?;
    let registered =
        run_schtasks(&["/Query".as_ref(), "/TN".as_ref(), TASK.as_ref()]).is_ok_and(|output| output.status.success());
    if registered {
        return Err(format!(
            "Task Scheduler kept the task: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let root = root().map_err(|error| error.to_string())?;
    let _ = std::fs::remove_dir_all(&root);
    if let Some(parent) = root.parent() {
        // Only when nothing else of OpenGG is there.
        let _ = std::fs::remove_dir(parent);
    }
    Ok(())
}

/// A folder that is a folder, not a link to somewhere else: `OpenGG`, `cpu-sensors` and the version's own.
fn create_dir(directory: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(directory)?;
    for path in directory.ancestors().take(3) {
        if std::fs::symlink_metadata(path)?.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(std::io::Error::other("refusing a redirected folder"));
        }
    }
    Ok(())
}

fn write_checked(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if std::fs::symlink_metadata(path)
        .is_ok_and(|metadata| metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0)
    {
        std::fs::remove_file(path)?;
    }
    let mut file = OpenOptions::new().write(true).create(true).truncate(true).open(path)?;
    file.write_all(bytes)?;
    drop(file);
    if Sha256::digest(std::fs::read(path)?) != Sha256::digest(bytes) {
        return Err(std::io::Error::other("integrity check failed"));
    }
    Ok(())
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The task: no trigger (OpenGG runs it), the user's own account with its highest rights, only while they are
/// signed in, no time limit, also on battery, one helper at a time.
fn task_xml(sid: &str, helper: &Path, directory: &Path, pipe: &str) -> String {
    let sid = escape(sid);
    let helper = escape(&helper.display().to_string());
    let directory = escape(&directory.display().to_string());
    let pipe = escape(pipe);
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Description>Starts the OpenGG CPU sensor helper (LibreHardwareMonitor) with administrator rights when OpenGG asks for it, without a UAC prompt. Turn it off from OpenGG's OLED page.</Description>
  </RegistrationInfo>
  <Principals>
    <Principal id="Author">
      <UserId>{sid}</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>HighestAvailable</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>true</AllowHardTerminate>
    <StartWhenAvailable>false</StartWhenAvailable>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <Enabled>true</Enabled>
    <Hidden>true</Hidden>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>7</Priority>
    <IdleSettings>
      <StopOnIdleEnd>false</StopOnIdleEnd>
      <RestartOnIdle>false</RestartOnIdle>
    </IdleSettings>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>"{helper}"</Command>
      <Arguments>--serve {pipe} {sid}</Arguments>
      <WorkingDirectory>{directory}</WorkingDirectory>
    </Exec>
  </Actions>
</Task>
"#
    )
}

/// Run `exe` elevated (the UAC prompt) and wait for its exit code.
fn run_elevated(exe: &Path, parameters: &str) -> Result<u32, String> {
    let file: Vec<u16> = exe.as_os_str().encode_wide().chain(Some(0)).collect();
    let verb: Vec<u16> = "runas".encode_utf16().chain(Some(0)).collect();
    let parameters: Vec<u16> = parameters.encode_utf16().chain(Some(0)).collect();
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: verb.as_ptr(),
        lpFile: file.as_ptr(),
        lpParameters: parameters.as_ptr(),
        nShow: SW_HIDE,
        ..Default::default()
    };
    // SAFETY: info is a correctly sized SHELLEXECUTEINFOW whose string pointers are NUL-terminated buffers that
    // live until the call returns; hProcess is written by the call.
    if unsafe { ShellExecuteExW(&mut info) } == 0 || info.hProcess.is_null() {
        return Err("The administrator permission was not given, or Windows could not start OpenGG.".to_string());
    }
    // SAFETY: SEE_MASK_NOCLOSEPROCESS hands the new process handle to the caller, who owns it from here on.
    let process = unsafe { OwnedHandle::from_raw_handle(info.hProcess) };
    let mut code = 0;
    // SAFETY: process is a live process handle owned above; code is a writable u32.
    let waited = unsafe {
        WaitForSingleObject(std::os::windows::io::AsRawHandle::as_raw_handle(&process), INFINITE);
        GetExitCodeProcess(std::os::windows::io::AsRawHandle::as_raw_handle(&process), &mut code)
    };
    if waited == 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    Ok(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_sid_is_taken_from_the_command_line() {
        assert!(valid_sid("S-1-5-21-1004336348-1177238915-682003330-1001"));
        for bad in ["", "S-1-", "S-1-5-", "S-1-5 x", "S-1-5-21&calc", "X-1-5"] {
            assert!(!valid_sid(bad), "{bad}");
        }
    }

    #[test]
    fn the_task_runs_the_protected_helper_with_the_highest_rights_and_no_trigger() {
        let xml = task_xml(
            "S-1-5-21-1-2-3-1001",
            Path::new(r"C:\Program Files\OpenGG\cpu-sensors\abc\opengg-cpu-sensors.exe"),
            Path::new(r"C:\Program Files\OpenGG\cpu-sensors\abc"),
            "opengg-cpu-096-0123",
        );
        assert!(xml.contains("<RunLevel>HighestAvailable</RunLevel>"));
        assert!(xml.contains("<LogonType>InteractiveToken</LogonType>"));
        assert!(xml.contains("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>"));
        assert!(xml.contains("<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>"));
        assert!(!xml.contains("<Triggers>"), "run by OpenGG only");
        assert!(xml.contains(r#"<Command>"C:\Program Files\OpenGG\cpu-sensors\abc\opengg-cpu-sensors.exe"</Command>"#));
        assert!(xml.contains("<Arguments>--serve opengg-cpu-096-0123 S-1-5-21-1-2-3-1001</Arguments>"));
        assert_eq!(escape(r#"a&b<"c">"#), "a&amp;b&lt;&quot;c&quot;&gt;");
    }

    #[test]
    fn the_helper_is_kept_under_program_files() {
        let path = helper().unwrap();
        let text = path.display().to_string().to_ascii_lowercase();
        assert!(text.contains(r"program files\opengg\cpu-sensors\"), "{text}");
        assert!(schtasks().unwrap().ends_with(r"System32\schtasks.exe"));
    }
}
