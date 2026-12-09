//! Linux: one window per session.
//!
//! The window started at login waits in the tray. Opening OpenGG from the applications menu then runs a second
//! `opengg gui`: it finds the first one's socket in `$XDG_RUNTIME_DIR` (private to the user), asks it to show its
//! window, and stops, instead of opening a second window with a second tray icon.

use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;

/// What `opengg gui` found when it started.
pub enum Claim {
    /// This is the only window: it listens here for the next `opengg gui`. `None` when the session has no runtime
    /// directory, so nothing can be shared and every launch opens a window, as before.
    Owned(Option<UnixListener>),
    /// A window was already open and was asked to come forward.
    Forwarded,
}

fn socket_path() -> Option<PathBuf> {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")?;
    Some(PathBuf::from(runtime).join("opengg-gui.sock"))
}

/// Become the session's window, or bring the one already open forward.
pub fn claim() -> Claim {
    let Some(path) = socket_path() else {
        return Claim::Owned(None);
    };
    // The open window shows itself on any connection: the stream carries nothing.
    if UnixStream::connect(&path).is_ok() {
        return Claim::Forwarded;
    }
    // Nobody answers: the file, if any, was left by a window that did not close cleanly.
    let _ = std::fs::remove_file(&path);
    match UnixListener::bind(&path) {
        Ok(listener) => Claim::Owned(Some(listener)),
        Err(error) => {
            tracing::warn!("Another `opengg gui` will open a second window: {error}");
            Claim::Owned(None)
        }
    }
}

/// Show the window whenever another `opengg gui` connects.
pub(super) fn listen(listener: UnixListener, app: tauri::AppHandle) {
    let spawned = std::thread::Builder::new()
        .name("opengg-single-instance".to_string())
        .spawn(move || {
            for stream in listener.incoming() {
                if stream.is_ok() {
                    super::show_window(&app);
                }
            }
        });
    if let Err(error) = spawned {
        tracing::warn!("Another `opengg gui` will open a second window: {error}");
    }
}

/// Remove the socket when the window closes, so the next launch does not try a dead one first.
pub(super) fn release() {
    if let Some(path) = socket_path() {
        let _ = std::fs::remove_file(path);
    }
}
