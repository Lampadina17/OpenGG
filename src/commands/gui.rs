//! `opengg gui`: the window of the keyboard: lighting, OLED, system monitor and key bindings.

use opengg::Result;
use opengg::devices::DeviceManager;

pub(crate) fn cmd_gui(manager: &DeviceManager, tray: bool) -> Result<()> {
    // One window per session: a second `opengg gui` brings the open one forward and stops.
    #[cfg(target_os = "linux")]
    let instance = match opengg::gui::single_instance::claim() {
        opengg::gui::single_instance::Claim::Forwarded => return Ok(()),
        opengg::gui::single_instance::Claim::Owned(listener) => listener,
    };
    if manager
        .first_device_of_type(opengg::devices::DeviceType::Keyboard)
        .is_some()
    {
        crate::warn_if_gg_engine_running();
    }
    let launch = opengg::gui::Launch {
        tray,
        #[cfg(target_os = "linux")]
        instance,
    };
    opengg::gui::run(daemon(), launch)
}

/// On Linux the window drives the keyboard through the OpenGG service, which keeps the lighting and the OLED
/// going after the window closes. It starts the service when it is installed; with no service (an AppImage, a
/// binary run from the source tree) it runs the daemon in its own process, as the app does on Windows.
#[cfg(target_os = "linux")]
fn daemon() -> Option<tokio::sync::mpsc::UnboundedSender<opengg::device_state::Lighting>> {
    use opengg::gui::service::{Service, connect};
    match connect() {
        Service::Linked(requests) => Some(requests),
        Service::Absent => Some(crate::daemon::spawn_in_thread()),
        Service::Unusable => None,
    }
}

#[cfg(not(target_os = "linux"))]
fn daemon() -> Option<tokio::sync::mpsc::UnboundedSender<opengg::device_state::Lighting>> {
    None
}
