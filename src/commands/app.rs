//! The app mode of Windows: the window, the tray icon and the device control.
//!
//! Started without a command, `opengg` behaves like the program it replaces:
//! the editor window is open, the device control and the statistics on the
//! panel run in the background, and closing the window puts the app in the
//! notification area instead of stopping it.

use opengg::Result;

use crate::daemon::spawn_in_thread;

/// Start the app.
#[cfg(windows)]
pub(crate) fn cmd_app() -> Result<()> {
    // The daemon owns the screens of the keyboards. When one already runs (the
    // autostart entry starts it at login), the window does not start a second
    // one: it paints the lighting itself and leaves the screens to that daemon.
    let daemon_already_runs = crate::instance::daemon_is_running();

    opengg::gui::run(
        if daemon_already_runs {
            // No daemon of our own: the window talks to the keyboard directly.
            None
        } else {
            // The daemon owns the lighting of the keyboard while it runs: the window
            // tells it what to paint over this channel.
            Some(spawn_in_thread())
        },
        opengg::gui::Launch::default(),
    )
}
