//! `opengg gui`: the window of the keyboard: lighting, OLED, system monitor and key bindings.

use opengg::Result;
use opengg::devices::DeviceManager;

pub(crate) fn cmd_gui(manager: &DeviceManager) -> Result<()> {
    if manager
        .first_device_of_type(opengg::devices::DeviceType::Keyboard)
        .is_some()
    {
        crate::warn_if_gg_engine_running();
    }
    opengg::gui::run(None)
}
