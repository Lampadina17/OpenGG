//! Linux: the window in the tray at login, from an XDG autostart file (`~/.config/autostart/opengg.desktop`).
//!
//! The daemon there is the systemd user service, which the window enables; this entry starts the window itself,
//! hidden (`opengg gui --tray`). `opengg autostart` and the Settings page both write it.

use std::path::PathBuf;

use crate::{Error, Result};

/// The command line the entry starts: this executable, the window, hidden in the tray.
pub fn entry_command() -> Result<String> {
    let exe = std::env::current_exe()?;
    Ok(format!("\"{}\" gui --tray", exe.display()))
}

/// The XDG autostart file: `$XDG_CONFIG_HOME/autostart/opengg.desktop`.
fn desktop_entry() -> Result<PathBuf> {
    let base = directories::BaseDirs::new()
        .ok_or_else(|| Error::FileSystemError("no home directory for the autostart entry".to_string()))?;
    Ok(base.config_dir().join("autostart").join("opengg.desktop"))
}

/// Write the entry; the command line it starts comes back.
pub fn enable() -> Result<String> {
    let command = entry_command()?;
    let path = desktop_entry()?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let entry = format!(
        "[Desktop Entry]\nType=Application\nName=OpenGG\nComment=OpenGG in the tray\nExec={command}\nIcon=opengg\n\
         Terminal=false\nX-GNOME-Autostart-enabled=true\n"
    );
    std::fs::write(&path, entry)?;
    Ok(command)
}

/// Remove the entry; `false` when there was none.
pub fn disable() -> Result<bool> {
    match std::fs::remove_file(desktop_entry()?) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error.into()),
    }
}

/// The command line the entry starts, when there is one.
pub fn status() -> Result<Option<String>> {
    let entry = match std::fs::read_to_string(desktop_entry()?) {
        Ok(entry) => entry,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    Ok(entry
        .lines()
        .find_map(|line| line.strip_prefix("Exec="))
        .map(str::to_string))
}
