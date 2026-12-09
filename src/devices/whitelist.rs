//! The whitelist: which devices OpenGG drives beyond the lighting.
//!
//! A device is on the whitelist once it is tested end to end on hardware. Today that is one keyboard, the Apex
//! Pro Gen 3 (2024, `0x1640`), and it gets every feature. Every other keyboard gets its lighting and nothing more:
//! the OLED, on-board profiles, actuation and key bindings the project inherited for it are refused. No headset
//! and no mouse is on the whitelist, so they are refused entirely. The inherited code stays in the tree, checked
//! at best against GG's device specifications (see `docs/opengg/reference/supported-devices.md`), for whoever tests a
//! model end to end and adds it here.
//!
//! **Unsafe mode** lifts the whitelist for the devices someone has worked on: a keyboard with a class of its own
//! ([`keyboard_class`] is not `Generic`), a headset of the Nova table (Nova 4/5/7, Nova Pro, Arctis 7+), a mouse of the Modern family or a Rival 600. Those get the
//! whole support the project inherited for them, untested on hardware, persistent writes included. A device nobody
//! has worked on (a generic keyboard, a generic headset, an unknown mouse) stays where it was: lighting only, or
//! refused. It is off by default, turned on by the user (`unsafe_mode = true` in
//! `config.toml`, or the switch in the window), and read by the window, the daemon and the CLI alike. It does not
//! hand OpenGG's own Keybind editor to other keyboards: it is written for the `0x1640` alone, not inherited support.
//! The OLED modes reach another keyboard with a known OLED family in unsafe mode, once the user picks a mode for it
//! (`keyboards::oled`, the owner's rule of 2026-12-09).
//!
//! The rule is enforced where a device is opened: [`DeviceManager::open_keyboard`] wraps every keyboard off the
//! whitelist in [`Untested`], and [`DeviceManager::open_headset`] and [`DeviceManager::open_mouse`] refuse.
//!
//! [`DeviceManager::open_keyboard`]: super::DeviceManager::open_keyboard
//! [`DeviceManager::open_headset`]: super::DeviceManager::open_headset
//! [`DeviceManager::open_mouse`]: super::DeviceManager::open_mouse

use std::sync::atomic::{AtomicBool, Ordering};

use async_trait::async_trait;

use super::discovery::{KeyboardClass, keyboard_class};
use super::headsets::nova7::nova7_model;

use super::hid_reports::{MappingEntry, MappingLayer};
use super::key_mapping::{KeyAddress, KeyId, KeyMapping};
use super::keyboards::mappings;
use super::keyboards::{Keyboard, apex_pro, io_gate, onboard};
use super::zone_mapping::{ZoneEffect, ZoneMapping as ZoneMap};
use super::{Device, DeviceInfo, DeviceType, product_ids};
use crate::rgb::{Color, PerKeyEffect};
use crate::{Error, Result};

/// The keyboards tested end to end: every feature.
pub const TESTED_KEYBOARDS: &[u16] = &[product_ids::APEX_PRO_2024];

/// The headsets tested end to end: none yet.
pub const TESTED_HEADSETS: &[u16] = &[];

/// The mice tested end to end: none yet.
pub const TESTED_MICE: &[u16] = &[];

/// Unsafe mode, as the process last read it from `config.toml` or the window set it.
static UNSAFE_MODE: AtomicBool = AtomicBool::new(false);

/// Turn unsafe mode on or off for this process. Devices opened before keep what they were opened with.
pub fn set_unsafe_mode(on: bool) {
    UNSAFE_MODE.store(on, Ordering::Relaxed);
}

/// Whether unsafe mode is on: the whitelist is lifted.
pub fn unsafe_mode() -> bool {
    UNSAFE_MODE.load(Ordering::Relaxed)
}

/// Whether someone has worked on this keyboard: discovery builds it as a class of its own, not the generic one.
pub fn has_inherited_keyboard_support(product_id: u16) -> bool {
    keyboard_class(product_id) != KeyboardClass::Generic
}

/// Whether someone has worked on this headset: a Nova 7 family model.
pub fn has_inherited_headset_support(product_id: u16) -> bool {
    nova7_model(product_id).is_some()
}

/// Whether someone has worked on this mouse: a Modern family model or a Rival 600.
pub fn has_inherited_mouse_support(product_id: u16) -> bool {
    super::mice::protocol_for(product_id).is_some()
}

/// Whether OpenGG drives this keyboard beyond the lighting: on the whitelist, or worked on and in unsafe mode.
pub fn is_allowed_keyboard(product_id: u16) -> bool {
    is_tested_keyboard(product_id) || (unsafe_mode() && has_inherited_keyboard_support(product_id))
}

/// Whether OpenGG drives this headset: on the whitelist, or worked on and in unsafe mode.
pub fn is_allowed_headset(product_id: u16) -> bool {
    is_tested_headset(product_id) || (unsafe_mode() && has_inherited_headset_support(product_id))
}

/// Whether OpenGG drives this mouse: on the whitelist, or worked on and in unsafe mode.
pub fn is_allowed_mouse(product_id: u16) -> bool {
    is_tested_mouse(product_id) || (unsafe_mode() && has_inherited_mouse_support(product_id))
}

/// Whether this keyboard is on the whitelist.
pub fn is_tested_keyboard(product_id: u16) -> bool {
    TESTED_KEYBOARDS.contains(&product_id)
}

/// Whether this headset is on the whitelist.
pub fn is_tested_headset(product_id: u16) -> bool {
    TESTED_HEADSETS.contains(&product_id)
}

/// Whether this mouse is on the whitelist.
pub fn is_tested_mouse(product_id: u16) -> bool {
    TESTED_MICE.contains(&product_id)
}

/// The error a feature answers on a device off the whitelist.
pub fn not_tested(what: &str) -> Error {
    Error::Other(format!(
        "{what} is not available on this device: it is not tested end to end, so OpenGG drives only its lighting \
         (unsafe mode lifts this).          The Apex Pro Gen 3 (2024, 0x1640) is the tested keyboard"
    ))
}

/// A keyboard off the whitelist: the lighting goes through, everything else is refused without a byte sent.
pub struct Untested {
    inner: Box<dyn Keyboard>,
}

impl Untested {
    pub fn wrap(inner: Box<dyn Keyboard>) -> Box<dyn Keyboard> {
        Box::new(Self { inner })
    }
}

impl Device for Untested {
    fn info(&self) -> &DeviceInfo {
        self.inner.info()
    }
    fn device_type(&self) -> DeviceType {
        self.inner.device_type()
    }
    fn initialize(&mut self) -> Result<()> {
        self.inner.initialize()
    }
    fn close(&mut self) -> Result<()> {
        self.inner.close()
    }
    fn is_connected(&self) -> bool {
        self.inner.is_connected()
    }
    fn send_raw(&mut self, data: &[u8]) -> Result<()> {
        self.inner.send_raw(data)
    }
    fn receive_raw(&mut self, buf: &mut [u8]) -> Result<usize> {
        self.inner.receive_raw(buf)
    }
    fn optimized_write(&mut self, reports: &[&[u8]]) -> Result<()> {
        self.inner.optimized_write(reports)
    }
}

#[async_trait]
impl Keyboard for Untested {
    // === Lighting: always allowed ===

    async fn set_color(&mut self, color: Color) -> Result<()> {
        self.inner.set_color(color).await
    }
    async fn set_zone_colors(&mut self, colors: &[Color]) -> Result<()> {
        self.inner.set_zone_colors(colors).await
    }
    fn zone_count(&self) -> usize {
        self.inner.zone_count()
    }
    fn lighting_zone_count(&self) -> usize {
        self.inner.lighting_zone_count()
    }
    async fn set_brightness(&mut self, brightness: u8) -> Result<()> {
        self.inner.set_brightness(brightness).await
    }
    async fn apply(&mut self) -> Result<()> {
        self.inner.apply().await
    }
    fn supports_per_key_rgb(&self) -> bool {
        self.inner.supports_per_key_rgb()
    }
    fn get_key_mapping(&self) -> Option<&KeyMapping> {
        self.inner.get_key_mapping()
    }
    async fn set_key_color(&mut self, key_id: KeyId, color: Color) -> Result<()> {
        self.inner.set_key_color(key_id, color).await
    }
    async fn set_key_colors(&mut self, key_colors: &[(KeyId, Color)]) -> Result<()> {
        self.inner.set_key_colors(key_colors).await
    }
    async fn set_key_color_direct(&mut self, address: KeyAddress, color: Color) -> Result<()> {
        self.inner.set_key_color_direct(address, color).await
    }
    async fn set_key_colors_direct(&mut self, key_colors: &[(KeyAddress, Color)]) -> Result<()> {
        self.inner.set_key_colors_direct(key_colors).await
    }
    async fn clear_per_key_rgb(&mut self) -> Result<()> {
        self.inner.clear_per_key_rgb().await
    }
    async fn set_key_region(&mut self, start_hid: u8, count: u8, color: Color) -> Result<()> {
        self.inner.set_key_region(start_hid, count, color).await
    }
    fn get_zone_mapping(&self) -> Option<&ZoneMap> {
        self.inner.get_zone_mapping()
    }
    async fn set_zone_effect(&mut self, effect: ZoneEffect) -> Result<()> {
        self.inner.set_zone_effect(effect).await
    }
    async fn simulate_per_key_with_zones(&mut self, key_colors: &[(KeyId, Color)]) -> Result<()> {
        self.inner.simulate_per_key_with_zones(key_colors).await
    }
    async fn set_zone_colors_with_retry(&mut self, colors: &[Color], max_retries: usize) -> Result<()> {
        self.inner.set_zone_colors_with_retry(colors, max_retries).await
    }
    async fn test_zone_reliability(&mut self) -> Result<Vec<bool>> {
        self.inner.test_zone_reliability().await
    }
    fn supports_per_key_effects(&self) -> bool {
        self.inner.supports_per_key_effects()
    }
    async fn set_per_key_effect(&mut self, effect: PerKeyEffect) -> Result<()> {
        self.inner.set_per_key_effect(effect).await
    }
    fn get_per_key_effect(&self) -> Option<&PerKeyEffect> {
        self.inner.get_per_key_effect()
    }
    async fn trigger_key_reactive(&mut self, keys: &[KeyId], duration: f32) -> Result<()> {
        self.inner.trigger_key_reactive(keys, duration).await
    }
    async fn apply_per_key_effect_with_brightness(&mut self, brightness: f32) -> Result<()> {
        self.inner.apply_per_key_effect_with_brightness(brightness).await
    }
    async fn convert_per_key_to_zones(&mut self, effect: &PerKeyEffect) -> Result<()> {
        self.inner.convert_per_key_to_zones(effect).await
    }
    fn get_rgb_performance_stats(&self) -> Option<&crate::performance::PerformanceStats> {
        self.inner.get_rgb_performance_stats()
    }
    fn get_optimal_frame_time(&self) -> Option<std::time::Duration> {
        self.inner.get_optimal_frame_time()
    }
    fn cleanup_rgb_caches(&mut self) {
        self.inner.cleanup_rgb_caches();
    }
    fn set_performance_optimization(&mut self, enabled: bool) {
        self.inner.set_performance_optimization(enabled);
    }

    // === Screen: refused ===

    fn has_screen(&self) -> bool {
        false
    }
    fn screen_layout(&self) -> crate::screen::BitmapLayout {
        self.inner.screen_layout()
    }
    async fn write_raw_command(&mut self, _code: u8) -> Result<()> {
        Err(not_tested("A raw command"))
    }
    async fn write_screen(&mut self, _bitmap: &crate::screen::ScreenBitmap, _slot: u8) -> Result<()> {
        Err(not_tested("The OLED screen"))
    }
    async fn write_screen_gamesense(&mut self, _bitmap: &crate::screen::ScreenBitmap) -> Result<()> {
        Err(not_tested("The OLED screen"))
    }
    async fn release_screen(&mut self) -> Result<()> {
        Err(not_tested("The OLED screen"))
    }

    // === Actuation: refused ===

    fn read_actuation_point(&mut self) -> Result<u8> {
        Err(not_tested("Actuation"))
    }
    fn set_actuation_point(&mut self, _value: u8) -> Result<()> {
        Err(not_tested("Actuation"))
    }
    fn set_actuation_point_mm(&mut self, _mm: f32) -> Result<()> {
        Err(not_tested("Actuation"))
    }

    // === On-board profiles and key bindings: refused ===

    fn onboard_codec(&self) -> Option<&'static dyn onboard::OnboardProfileCodec> {
        None
    }
    fn begin_onboard_transaction(&self) -> Result<io_gate::DeviceIoGuard<'_>> {
        Err(not_tested("On-board profiles"))
    }
    fn supports_onboard_profile(&self) -> bool {
        false
    }
    async fn read_onboard_profile(&self, _profile: u8) -> Result<onboard::ProfileImage> {
        Err(not_tested("On-board profiles"))
    }
    fn board_layout(&self) -> Result<Option<apex_pro::gen3::editor::BoardLayout>> {
        Err(not_tested("The layout query"))
    }
    async fn read_onboard_profile_region(&self, _profile: u8, _pulls: usize) -> Result<onboard::ProfileImage> {
        Err(not_tested("On-board profiles"))
    }
    async fn restore_onboard_profile_region(&self, _profile: u8, _region: &[u8]) -> Result<onboard::WriteStats> {
        Err(not_tested("On-board profiles"))
    }
    async fn canary_write_onboard(&self, _plan: &apex_pro::gen3::editor::CanaryPlan) -> Result<onboard::WriteStats> {
        Err(not_tested("On-board profiles"))
    }
    async fn canary_deploy_onboard(&self, _proof: &apex_pro::gen3::editor::DeployProof) -> Result<()> {
        Err(not_tested("On-board profiles"))
    }
    async fn write_onboard_profile(&self, _profile: u8, _payload: &[u8]) -> Result<onboard::WriteStats> {
        Err(not_tested("On-board profiles"))
    }
    async fn load_onboard_profile(&self, _profile: u8) -> Result<()> {
        Err(not_tested("On-board profiles"))
    }
    async fn write_live_mappings(&self, _bindings: &mappings::LiveBindings) -> Result<()> {
        Err(not_tested("Key bindings"))
    }
    fn send_analog_setting(&mut self, _setting: &apex_pro::tkl_2023::AnalogSetting) -> Result<Option<Vec<u8>>> {
        Err(not_tested("Live analog-key settings"))
    }
    fn read_gen3_profile(&mut self, _slot: u8) -> Result<apex_pro::tkl_2023::Gen3ProfileRead> {
        Err(not_tested("The on-board profile read"))
    }
    fn send_display_command(&mut self, _command: super::hid_reports::Apex2022DisplayCommand<'_>) -> Result<()> {
        Err(not_tested("The display commands"))
    }
    fn read_live_mappings(&self, _layer: MappingLayer) -> Result<Vec<MappingEntry>> {
        Err(not_tested("Key bindings"))
    }
    fn probe_live_mappings(&self, _layer: MappingLayer) -> Result<Vec<(String, Vec<u8>)>> {
        Err(not_tested("Key bindings"))
    }
    async fn push_profile(&self, _slot: u8, _blob: &[u8]) -> Result<()> {
        Err(not_tested("On-board profiles"))
    }
    fn probe_onboard_profile(&self, _slot: u8) -> Result<Vec<(String, Vec<u8>)>> {
        Err(not_tested("On-board profiles"))
    }
    async fn read_profile_blob(&self, _slot: u8) -> Result<Vec<u8>> {
        Err(not_tested("On-board profiles"))
    }
    async fn patch_profile(&self, _slot: u8, _base: &[u8], _blob: &[u8]) -> Result<()> {
        Err(not_tested("On-board profiles"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_apex_pro_gen3_is_on_the_whitelist() {
        assert!(is_tested_keyboard(product_ids::APEX_PRO_2024));
        assert!(!is_tested_keyboard(product_ids::APEX_PRO_TKL_2023));
        assert!(!is_tested_keyboard(0x1612));
    }

    #[test]
    fn unsafe_mode_lifts_the_whitelist_only_for_devices_someone_worked_on() {
        // 0xFFFF: a product ID nobody has worked on, as keyboard, headset and mouse.
        let nobody = 0xFFFF;
        let other = product_ids::APEX_PRO_TKL_2023;
        assert!(!is_allowed_keyboard(other));
        set_unsafe_mode(true);
        let lifted = (
            is_allowed_keyboard(other),
            is_allowed_headset(product_ids::ARCTIS_NOVA_7_TX),
            is_allowed_mouse(product_ids::AEROX_3),
        );
        let still_blocked = (
            is_allowed_keyboard(nobody),
            is_allowed_headset(nobody),
            is_allowed_mouse(nobody),
        );
        let still_untested = is_tested_keyboard(other);
        set_unsafe_mode(false);
        assert_eq!(lifted, (true, true, true));
        assert_eq!(
            still_blocked,
            (false, false, false),
            "a device nobody worked on stays blocked"
        );
        assert!(!still_untested, "the tested list decides OpenGG's own 0x1640 editors");
        assert!(!is_allowed_keyboard(other));
    }

    #[test]
    fn the_refusal_names_the_tested_keyboard() {
        let text = not_tested("The OLED screen").to_string();
        assert!(
            text.contains("not tested end to end") && text.contains("0x1640"),
            "{text}"
        );
    }
}
