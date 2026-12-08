//! The app mode of Windows: the window, the tray icon and the device control.
//!
//! Started without a command, `opengg` behaves like the program it replaces:
//! the editor window is open, the device control and the statistics on the
//! panel run in the background, and closing the window puts the app in the
//! notification area instead of stopping it.

use opengg::Result;

use crate::daemon::cmd_daemon;
use crate::new_device_manager;

/// Start the app.
#[cfg(windows)]
pub(crate) fn cmd_app() -> Result<()> {
    // The daemon owns the screens of the keyboards. When one already runs (the
    // autostart entry starts it at login), the window does not start a second
    // one: it paints the lighting itself and leaves the screens to that daemon.
    let daemon_already_runs = crate::instance::daemon_is_running();

    // The daemon owns the lighting of the keyboard while it runs: the window
    // tells it what to paint over this channel.
    let (rgb_requests, rgb_incoming) = tokio::sync::mpsc::unbounded_channel();

    if !daemon_already_runs {
        // The device control runs on a thread of its own, with a runtime of its
        // own: the window needs the main thread.
        std::thread::Builder::new()
            .name("opengg-daemon".to_string())
            .spawn(|| {
                let Ok(runtime) = tokio::runtime::Builder::new_multi_thread().enable_all().build() else {
                    return;
                };
                runtime.block_on(async {
                    let Ok(manager) = new_device_manager() else {
                        return;
                    };
                    let _ = cmd_daemon(manager, Some(rgb_incoming)).await;
                });
            })
            .ok();
    }

    opengg::gui::run(if daemon_already_runs {
        // No daemon of our own: the window talks to the keyboard directly.
        None
    } else {
        Some(rgb_requests)
    })
}
