//! Command handlers split out of `main.rs`: the families that change rarely.

mod actuation;
#[cfg(all(windows, feature = "gui"))]
mod app;
mod device;
mod diagnostics;
#[cfg(feature = "gui")]
mod gui;
mod mouse;
mod oled;
mod onboard;
mod performance;
mod screen;
mod stats;

pub(crate) use actuation::cmd_actuation;
#[cfg(all(windows, feature = "gui"))]
pub(crate) use app::cmd_app;
pub(crate) use device::cmd_device;
pub(crate) use diagnostics::{cmd_bug_report, cmd_hid_logs, cmd_status, cmd_validate};
#[cfg(feature = "gui")]
pub(crate) use gui::cmd_gui;
pub(crate) use mouse::cmd_mouse;
pub(crate) use oled::cmd_oled;
pub(crate) use onboard::cmd_onboard;
pub(crate) use performance::{cmd_performance, cmd_test_device, cmd_verify_performance};
pub(crate) use screen::cmd_screen;
pub(crate) use stats::cmd_stats;
