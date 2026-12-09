//! Linux: the window and the OpenGG systemd user service.
//!
//! The service (`opengg daemon`, `assets/opengg.service`) drives the OLED and owns the lighting, as the daemon in
//! the app's own process does on Windows. The window starts it when it is installed and not running, restarts it
//! when it is too old to take the window's lighting, and sends it every lighting request over the loopback port.
//! The service keeps that choice and paints it again at login and when the keyboard comes back.

use std::io::ErrorKind;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use crate::device_state::Lighting;

const UNIT: &str = "opengg.service";
const PATH: &str = "/opengg/lighting";

/// How long a service that was just started or restarted has to open its port.
const START_WAIT: Duration = Duration::from_secs(10);

/// What the window found on the daemon's port.
pub enum Service {
    /// A daemon takes the window's lighting: the window sends it here.
    Linked(UnboundedSender<Lighting>),
    /// Nothing answers on the port and no service is installed: no daemon runs.
    Absent,
    /// Something answers on the port but does not take the window's lighting, and restarting the service did not
    /// change that; or the GameSense server, the daemon's only door, is turned off.
    Unusable,
}

enum Probe {
    Ready,
    Absent,
    Unusable,
}

fn probe(port: u16) -> Probe {
    match super::display::request(port, "GET", PATH, None) {
        Ok(body) if serde_json::from_slice::<bool>(&body).unwrap_or(false) => Probe::Ready,
        Ok(_) => Probe::Unusable,
        Err(error)
            if matches!(
                error.kind(),
                ErrorKind::ConnectionRefused | ErrorKind::TimedOut | ErrorKind::WouldBlock
            ) =>
        {
            Probe::Absent
        }
        // An older daemon answers 404 here.
        Err(_) => Probe::Unusable,
    }
}

fn systemctl(args: &[&str]) -> bool {
    Command::new("systemctl")
        .arg("--user")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

fn wait_ready(port: u16) -> bool {
    let deadline = Instant::now() + START_WAIT;
    while Instant::now() < deadline {
        if matches!(probe(port), Probe::Ready) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    false
}

/// Find the daemon, starting or restarting the user service when it is installed, and link the window to it.
///
/// Starting the service also enables it, so it runs at every login from then on: the user no longer runs
/// `systemctl --user enable --now opengg.service` by hand.
pub fn connect() -> Service {
    let config = crate::config::Config::load().unwrap_or_default();
    if !config.gamesense.enabled {
        return Service::Unusable;
    }
    let port = config.gamesense.port;
    let probe = probe(port);
    if matches!(probe, Probe::Ready) {
        return link(port);
    }
    let installed = systemctl(&["cat", UNIT]);
    match probe {
        Probe::Absent if installed => {
            tracing::info!("Starting the OpenGG service");
            if systemctl(&["enable", "--now", UNIT]) && wait_ready(port) {
                return link(port);
            }
            tracing::warn!("The OpenGG service did not start; the window paints the keyboard itself");
            Service::Unusable
        }
        Probe::Absent => Service::Absent,
        _ if installed => {
            tracing::info!("Restarting the OpenGG service, which does not take the window's lighting");
            if systemctl(&["restart", UNIT]) && wait_ready(port) {
                return link(port);
            }
            tracing::warn!("The OpenGG service does not take the window's lighting; the window paints it itself");
            Service::Unusable
        }
        _ => Service::Unusable,
    }
}

fn link(port: u16) -> Service {
    let (requests, incoming) = unbounded_channel();
    match std::thread::Builder::new()
        .name("opengg-service-lighting".to_string())
        .spawn(move || forward(port, incoming))
    {
        Ok(_) => Service::Linked(requests),
        Err(error) => {
            tracing::warn!("Could not start the lighting link to the OpenGG service: {error}");
            Service::Unusable
        }
    }
}

/// Send the window's lighting requests to the service, in order. A per-key request gets the service's answer.
fn forward(port: u16, mut incoming: UnboundedReceiver<Lighting>) {
    while let Some(lighting) = incoming.blocking_recv() {
        let (request, reply) = lighting.into_request();
        let result = serde_json::to_vec(&request)
            .map_err(|error| error.to_string())
            .and_then(|body| {
                super::display::request(port, "POST", PATH, Some(&body))
                    .map(|_| ())
                    .map_err(|error| format!("The OpenGG service did not take the lighting: {error}"))
            });
        if let Err(error) = &result {
            tracing::warn!("{error}");
        }
        if let Some(reply) = reply {
            let _ = reply.send(result);
        }
    }
}

/// The service as the Settings page shows it.
#[derive(serde::Serialize)]
pub(super) struct ServiceStatus {
    /// The unit file is installed (the `.deb` puts it in `/usr/lib/systemd/user`).
    installed: bool,
    /// It starts at every login.
    enabled: bool,
    /// It runs now.
    active: bool,
    /// The daemon on the port takes the window's lighting.
    ready: bool,
}

pub(super) fn status(port: u16) -> ServiceStatus {
    ServiceStatus {
        installed: systemctl(&["cat", UNIT]),
        enabled: systemctl(&["is-enabled", "--quiet", UNIT]),
        active: systemctl(&["is-active", "--quiet", UNIT]),
        ready: matches!(probe(port), Probe::Ready),
    }
}

/// Restart the service (enabling it too) and wait for its port. A window linked to it keeps its link: every
/// request opens a connection of its own.
pub(super) fn restart(port: u16) -> Result<(), String> {
    if !systemctl(&["cat", UNIT]) {
        return Err("The OpenGG service is not installed: install the .deb package".to_string());
    }
    if !systemctl(&["enable", UNIT]) || !systemctl(&["restart", UNIT]) {
        return Err("systemctl could not restart the OpenGG service".to_string());
    }
    if !wait_ready(port) {
        return Err("The OpenGG service restarted but does not answer: see `journalctl --user -u opengg`".to_string());
    }
    Ok(())
}
