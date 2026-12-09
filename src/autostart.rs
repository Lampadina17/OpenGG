//! OpenGG at login.
//!
//! On Windows, the daemon: the screen of a keyboard is fed by the daemon, the
//! editor only draws a preview. This module puts the daemon in the per-user
//! `Run` key of the registry, so a login starts it with no administrator right,
//! nothing outside the account that enabled it, and no service to install.
//!
//! On Linux the daemon is the systemd user service, which the window enables.
//! The entry here starts the window in the tray (`gui --tray`), from an XDG
//! autostart file in `~/.config/autostart`.
//!
//! The entry runs the executable that ran `autostart enable`, so it has to be
//! written again if the binary moves. `autostart status` compares the two and
//! says so.

#[cfg(not(all(target_os = "linux", feature = "gui")))]
use opengg::Error;
use opengg::Result;

use crate::cli::AutostartAction;

/// The key Windows reads at every login of the user.
#[cfg(windows)]
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

/// The value name this project owns. Nothing else in the key is touched.
#[cfg(windows)]
const VALUE_NAME: &str = "OpenGG";

/// The command line the entry starts: this executable, the daemon, no window.
#[cfg(not(all(target_os = "linux", feature = "gui")))]
pub(crate) fn entry_command() -> Result<String> {
    let exe = std::env::current_exe()?;
    Ok(format!("\"{}\" daemon --hidden", exe.display()))
}

/// The command line the entry starts: this executable, the window, hidden in the tray.
#[cfg(all(target_os = "linux", feature = "gui"))]
pub(crate) fn entry_command() -> Result<String> {
    opengg::gui::autostart::entry_command()
}

/// What the entry starts, in words.
#[cfg(not(all(target_os = "linux", feature = "gui")))]
const WHAT: &str = "The daemon";
#[cfg(all(target_os = "linux", feature = "gui"))]
const WHAT: &str = "The window, in the tray,";

/// Implement `opengg autostart`.
pub(crate) fn cmd(action: AutostartAction) -> Result<()> {
    match action {
        AutostartAction::Enable => {
            let command = enable()?;
            println!("{WHAT} now starts with the session: {command}");
            #[cfg(not(all(target_os = "linux", feature = "gui")))]
            println!("It feeds the screens of the keyboards; the editor only previews.");
            println!("Remove it again with `opengg autostart disable`.");
        }
        AutostartAction::Disable => {
            if disable()? {
                println!("{WHAT} no longer starts with the session.");
            } else {
                println!("No autostart entry was there.");
            }
        }
        AutostartAction::Status => match status()? {
            Some(command) => {
                println!("{WHAT} starts at login: {command}");
                if let Ok(current) = entry_command()
                    && current != command
                {
                    println!("That is not this executable ({current}).");
                    println!("Run `opengg autostart enable` to point the entry here.");
                }
            }
            None => println!("{WHAT} does not start at login."),
        },
    }
    Ok(())
}

/// Hide the console window of this process.
///
/// The autostart entry starts the daemon with `--hidden`, so a login leaves no
/// window on the desktop. A daemon started by hand keeps its console and its
/// log.
pub(crate) fn hide_console() {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Console::GetConsoleWindow;
        use windows_sys::Win32::UI::WindowsAndMessaging::{SW_HIDE, ShowWindow};

        // SAFETY: both calls act on the console window of this process only.
        unsafe {
            let window = GetConsoleWindow();
            if !window.is_null() {
                ShowWindow(window, SW_HIDE);
            }
        }
    }
}

#[cfg(windows)]
fn enable() -> Result<String> {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey, RegCreateKeyExW,
        RegSetValueExW,
    };

    let command = entry_command()?;
    let key = wide(RUN_KEY);
    let mut opened: HKEY = std::ptr::null_mut();
    // SAFETY: the two strings are NUL-terminated and every other pointer is
    // either null (the call accepts it) or points at a local it fills.
    let status = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            0,
            std::ptr::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            std::ptr::null(),
            &mut opened,
            std::ptr::null_mut(),
        )
    };
    if status != ERROR_SUCCESS {
        return Err(registry_error("opening the Run key", status));
    }

    let name = wide(VALUE_NAME);
    // REG_SZ counts the NUL terminator, so it is written with the value.
    let bytes: Vec<u8> = command.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
    // SAFETY: the key is open with KEY_SET_VALUE, the name is NUL-terminated and
    // the buffer holds `bytes.len()` readable bytes.
    let status = unsafe { RegSetValueExW(opened, name.as_ptr(), 0, REG_SZ, bytes.as_ptr(), bytes.len() as u32) };
    // SAFETY: the key was opened by this function and is closed once.
    unsafe { RegCloseKey(opened) };
    if status != ERROR_SUCCESS {
        return Err(registry_error("writing the autostart entry", status));
    }
    Ok(command)
}

#[cfg(windows)]
fn disable() -> Result<bool> {
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, RegCloseKey, RegDeleteValueW, RegOpenKeyExW,
    };

    let key = wide(RUN_KEY);
    let mut opened: HKEY = std::ptr::null_mut();
    // SAFETY: the string is NUL-terminated and `opened` is a local the call fills.
    let status = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, key.as_ptr(), 0, KEY_SET_VALUE, &mut opened) };
    if status == ERROR_FILE_NOT_FOUND {
        return Ok(false);
    }
    if status != ERROR_SUCCESS {
        return Err(registry_error("opening the Run key", status));
    }

    let name = wide(VALUE_NAME);
    // SAFETY: the key is open with KEY_SET_VALUE and the name is NUL-terminated.
    let status = unsafe { RegDeleteValueW(opened, name.as_ptr()) };
    // SAFETY: the key was opened by this function and is closed once.
    unsafe { RegCloseKey(opened) };
    match status {
        ERROR_SUCCESS => Ok(true),
        ERROR_FILE_NOT_FOUND => Ok(false),
        other => Err(registry_error("removing the autostart entry", other)),
    }
}

#[cfg(windows)]
fn status() -> Result<Option<String>> {
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};

    let key = wide(RUN_KEY);
    let name = wide(VALUE_NAME);
    let mut bytes: u32 = 0;
    let mut kind: u32 = 0;
    // SAFETY: the strings are NUL-terminated; a null buffer with size 0 asks the
    // call for the size of the value instead of its content.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            &mut kind,
            std::ptr::null_mut(),
            &mut bytes,
        )
    };
    if status == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    if status != ERROR_SUCCESS && status != ERROR_MORE_DATA {
        return Err(registry_error("reading the autostart entry", status));
    }

    let mut buffer = vec![0u8; bytes as usize];
    // SAFETY: the buffer holds `bytes` writable bytes, the size passed is its
    // length, and the strings stay NUL-terminated.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            &mut kind,
            buffer.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    if status != ERROR_SUCCESS {
        return Err(registry_error("reading the autostart entry", status));
    }
    Ok(Some(utf16_string(&buffer[..bytes as usize])))
}

#[cfg(all(target_os = "linux", feature = "gui"))]
fn enable() -> Result<String> {
    opengg::gui::autostart::enable()
}

#[cfg(all(target_os = "linux", feature = "gui"))]
fn disable() -> Result<bool> {
    opengg::gui::autostart::disable()
}

#[cfg(all(target_os = "linux", feature = "gui"))]
fn status() -> Result<Option<String>> {
    opengg::gui::autostart::status()
}

#[cfg(not(any(windows, all(target_os = "linux", feature = "gui"))))]
fn enable() -> Result<String> {
    Err(Error::Other(
        "this build has no autostart entry (Windows, or Linux with the window)".to_string(),
    ))
}

#[cfg(not(any(windows, all(target_os = "linux", feature = "gui"))))]
fn disable() -> Result<bool> {
    Err(Error::Other(
        "this build has no autostart entry (Windows, or Linux with the window)".to_string(),
    ))
}

#[cfg(not(any(windows, all(target_os = "linux", feature = "gui"))))]
fn status() -> Result<Option<String>> {
    Ok(None)
}

/// Decode the bytes of a `REG_SZ` value, terminator included.
#[cfg(windows)]
fn utf16_string(bytes: &[u8]) -> String {
    let mut units: Vec<u16> = bytes
        .chunks(2)
        .filter(|pair| pair.len() == 2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    while units.last() == Some(&0) {
        units.pop();
    }
    String::from_utf16_lossy(&units)
}

/// A NUL-terminated UTF-16 string for the wide registry API.
#[cfg(windows)]
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

#[cfg(windows)]
fn registry_error(action: &str, code: u32) -> Error {
    Error::Other(format!(
        "{action}: {} (Windows error {code})",
        std::io::Error::from_raw_os_error(code as i32)
    ))
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn a_value_is_read_back_without_its_terminator() {
        let bytes: Vec<u8> = "C:\\Program Files\\OpenGG\\opengg.exe daemon --hidden\0"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        assert_eq!(
            utf16_string(&bytes),
            r"C:\Program Files\OpenGG\opengg.exe daemon --hidden"
        );
    }

    #[test]
    fn the_entry_runs_the_current_executable() {
        let command = entry_command().expect("path of the running test binary");
        assert!(command.starts_with('"'), "{command}");
        assert!(command.ends_with("\" daemon --hidden"), "{command}");
        let exe = std::env::current_exe().expect("current exe");
        assert!(command.contains(&exe.display().to_string()), "{command}");
    }
}
