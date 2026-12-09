//! The Settings page: OpenGG at login, the OpenGG service (Linux), the daemon's GameSense port and System Monitor
//! sampling, and where the configuration lives.

use serde::Serialize;
use tauri::State;

use super::AppState;

/// What the Settings page shows.
#[derive(Serialize)]
pub(super) struct SettingsState {
    version: &'static str,
    config_path: Option<String>,
    /// `None` when this platform's window cannot write a login entry (Windows: `opengg autostart`).
    autostart: Option<bool>,
    /// The command line the login entry starts, when there is one.
    autostart_command: Option<String>,
    /// The entry starts another executable than this one (the binary moved, or the entry came from a build tree).
    autostart_stale: bool,
    /// Linux only.
    #[cfg(target_os = "linux")]
    service: super::service::ServiceStatus,
    /// The window drives the keyboard through a daemon (the service, or the one in its own process).
    linked: bool,
    gamesense_port: u16,
    poll_interval_secs: u64,
}

/// What the page shows; `systemctl` and the port probe block, so this runs off the window's threads.
async fn read(state: &AppState) -> Result<SettingsState, String> {
    let (port, poll) = {
        let config = state.config.lock().map_err(|_| "Configuration is unavailable")?;
        (config.gamesense.port, config.stats.poll_interval_secs)
    };
    let linked = state.daemon.is_some();
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "linux")]
        let (autostart, autostart_command, autostart_stale) = {
            let command = super::autostart::status().map_err(|error| error.to_string())?;
            let current = super::autostart::entry_command().ok();
            let stale = command.is_some() && command != current;
            (Some(command.is_some()), command, stale)
        };
        #[cfg(not(target_os = "linux"))]
        let (autostart, autostart_command, autostart_stale) = (None, None, false);
        Ok(SettingsState {
            version: env!("CARGO_PKG_VERSION"),
            config_path: crate::config::Config::config_path().map(|path| path.display().to_string()),
            autostart,
            autostart_command,
            autostart_stale,
            #[cfg(target_os = "linux")]
            service: super::service::status(port),
            linked,
            gamesense_port: port,
            poll_interval_secs: poll,
        })
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub(super) async fn settings_state(state: State<'_, AppState>) -> Result<SettingsState, String> {
    read(&state).await
}

/// Start the window in the tray at every login, or stop doing so.
#[cfg(target_os = "linux")]
#[tauri::command]
pub(super) async fn set_autostart(state: State<'_, AppState>, on: bool) -> Result<SettingsState, String> {
    let result = if on {
        super::autostart::enable().map(|_| ())
    } else {
        super::autostart::disable().map(|_| ())
    };
    result.map_err(|error| error.to_string())?;
    read(&state).await
}

#[cfg(not(target_os = "linux"))]
#[tauri::command]
pub(super) async fn set_autostart(_on: bool) -> Result<SettingsState, String> {
    Err("On Windows, run `opengg autostart enable`".to_string())
}

/// Restart the OpenGG service, so it runs this build and reads the configuration again.
#[cfg(target_os = "linux")]
#[tauri::command]
pub(super) async fn restart_service(state: State<'_, AppState>) -> Result<SettingsState, String> {
    let port = state
        .config
        .lock()
        .map_err(|_| "Configuration is unavailable")?
        .gamesense
        .port;
    tauri::async_runtime::spawn_blocking(move || super::service::restart(port))
        .await
        .map_err(|error| error.to_string())??;
    read(&state).await
}

#[cfg(not(target_os = "linux"))]
#[tauri::command]
pub(super) async fn restart_service() -> Result<SettingsState, String> {
    Err("There is no OpenGG service on this platform".to_string())
}

/// Save the daemon's settings. The daemon reads them when it starts: the page offers the restart.
#[tauri::command]
pub(super) async fn set_daemon_settings(
    state: State<'_, AppState>,
    gamesense_port: u16,
    poll_interval_secs: u64,
) -> Result<SettingsState, String> {
    if gamesense_port < 1024 {
        return Err("Choose a port from 1024 to 65535".to_string());
    }
    if !(1..=60).contains(&poll_interval_secs) {
        return Err("Choose a sampling interval from 1 to 60 seconds".to_string());
    }
    {
        let mut config = state.config.lock().map_err(|_| "Configuration is unavailable")?;
        config.gamesense.port = gamesense_port;
        config.stats.poll_interval_secs = poll_interval_secs;
        config.save().map_err(|error| error.to_string())?;
    }
    read(&state).await
}
