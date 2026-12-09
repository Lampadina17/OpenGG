//! [EXPERIMENTAL] The full-size Apex 3 (`0x161A`), from upstream (Ven0m0's `apex.rs`).

use crate::Result;
use crate::devices::hid_reports::{APEX_3_REPORT_SIZE, Apex3Command, HidDeviceType, HidReportBuilder};
use crate::devices::key_mapping::{KeyId, KeyMapping};
use crate::devices::keyboards::{GenericKeyboard, Keyboard};
use crate::devices::zone_mapping::{ZoneEffect, ZoneMapping};
use crate::devices::{Device, DeviceInfo, DeviceType};
use crate::rgb::{Color, PerKeyEffect};
use async_trait::async_trait;

/// [EXPERIMENTAL] Apex 3 (`0x161A`): ten zones driven with GG's `set_led_colors` (`00 0B 00 <RGB x10>`) and
/// `global_brightness` (`00 0A 00 <level>`) in 33-byte output reports, from GG's decrypted device spec (`apex_3`,
/// 2026-10-25), untested on hardware. Never sends APPLY: on this board `00 09 00` is `save_to_flash`. GG also
/// sends a driver-mode frame (`00 03 00 00 01`) at start; its effect beyond button routing is not in the spec, so
/// it is not sent.
///
/// [EXPERIMENTAL] The Apex 150 (`0x1616`) is built as this class since 2026-12-09: GG's `apex-150` spec gives it the
/// same `00 0B 00` ten-LED frame and 33-byte reports, with brightness on `00 05 00`. Untested.
pub struct Apex3 {
    inner: GenericKeyboard,
}

impl Apex3 {
    /// Zones of the Apex 3 (GG `z1_color` .. `z10_color`).
    pub const ZONE_COUNT: usize = 10;

    /// Create from a generic keyboard.
    pub fn new(keyboard: GenericKeyboard) -> Self {
        Self { inner: keyboard }
    }

    /// The frame `set_zone_colors` sends: the given colours, the last one repeated over missing zones.
    pub fn colors_frame(colors: &[Color]) -> Apex3Command {
        let last = colors.last().copied().unwrap_or(Color::BLACK);
        Apex3Command::Colors(std::array::from_fn(|i| colors.get(i).copied().unwrap_or(last)))
    }

    fn send(&self, command: Apex3Command) -> Result<()> {
        let mut buf = [0u8; APEX_3_REPORT_SIZE];
        let size = HidReportBuilder::new(HidDeviceType::Keyboard).build_report(command, &mut buf)?;
        // Exactly 33 bytes, report ID first: the generic 65-byte path would not match this board's output report.
        self.inner.write_profile_packet(&buf[..size])
    }
}

impl Device for Apex3 {
    fn info(&self) -> &DeviceInfo {
        self.inner.info()
    }

    fn device_type(&self) -> DeviceType {
        self.inner.device_type()
    }

    fn initialize(&mut self) -> Result<()> {
        Ok(())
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
}

/// What the generic keyboard would do with these calls: its `00 21` zone and per-key frames, mapping and profile
/// commands, none of which the Apex 3's spec defines. Since keyboard reports go out as built they would arrive, so
/// they are refused.
fn not_on_the_apex_3(what: &str) -> crate::Error {
    crate::Error::DeviceCommunication(format!(
        "{what} is not available on the Apex 3: it takes only its 0x0B colours"
    ))
}

// Written out instead of `impl_keyboard_with_delegation!`: that macro hands the zone-effect, per-key and mapping
// calls to the generic keyboard, which would send its `00 21` frames to this board.
#[async_trait]
impl Keyboard for Apex3 {
    async fn apply(&mut self) -> Result<()> {
        Ok(())
    }

    async fn set_color(&mut self, color: Color) -> Result<()> {
        self.send(Apex3Command::Colors([color; Apex3::ZONE_COUNT]))
    }

    async fn set_zone_colors(&mut self, colors: &[Color]) -> Result<()> {
        self.send(Apex3::colors_frame(colors))
    }

    async fn set_brightness(&mut self, brightness: u8) -> Result<()> {
        let level = brightness.min(100);
        // The Apex 150 shares the Apex 3's spec family but takes brightness on `05` (GG `apex-150`).
        if self.info().product_id == crate::devices::product_ids::APEX_150 {
            return self.send(Apex3Command::Apex150Brightness(level));
        }
        self.send(Apex3Command::Brightness(level))
    }

    fn zone_count(&self) -> usize {
        Apex3::ZONE_COUNT
    }
    fn supports_per_key_rgb(&self) -> bool {
        false
    }
    fn get_key_mapping(&self) -> Option<&KeyMapping> {
        None
    }
    async fn clear_per_key_rgb(&mut self) -> Result<()> {
        self.set_color(Color::BLACK).await
    }
    async fn write_live_mappings(&self, _bindings: &crate::devices::keyboards::mappings::LiveBindings) -> Result<()> {
        Err(not_on_the_apex_3("Key mapping"))
    }
    fn read_live_mappings(
        &self,
        _layer: crate::devices::hid_reports::MappingLayer,
    ) -> Result<Vec<crate::devices::hid_reports::MappingEntry>> {
        Err(not_on_the_apex_3("Key mapping"))
    }
    fn probe_live_mappings(&self, _layer: crate::devices::hid_reports::MappingLayer) -> Result<Vec<(String, Vec<u8>)>> {
        Err(not_on_the_apex_3("Key mapping"))
    }
    fn probe_onboard_profile(&self, _slot: u8) -> Result<Vec<(String, Vec<u8>)>> {
        Err(not_on_the_apex_3("On-board profiles"))
    }
    async fn push_profile(&self, _slot: u8, _blob: &[u8]) -> Result<()> {
        Err(not_on_the_apex_3("On-board profiles"))
    }
    fn get_zone_mapping(&self) -> Option<&ZoneMapping> {
        None
    }
    async fn set_zone_effect(&mut self, _effect: ZoneEffect) -> Result<()> {
        Err(not_on_the_apex_3("Zone effects"))
    }
    async fn simulate_per_key_with_zones(&mut self, _key_colors: &[(KeyId, Color)]) -> Result<()> {
        Err(not_on_the_apex_3("Per-key colour"))
    }
    async fn set_zone_colors_with_retry(&mut self, colors: &[Color], _max_retries: usize) -> Result<()> {
        self.set_zone_colors(colors).await
    }
    async fn test_zone_reliability(&mut self) -> Result<Vec<bool>> {
        Err(not_on_the_apex_3("The zone reliability test"))
    }
    fn supports_per_key_effects(&self) -> bool {
        false
    }
    async fn set_per_key_effect(&mut self, _effect: PerKeyEffect) -> Result<()> {
        Err(not_on_the_apex_3("Per-key effects"))
    }
    fn get_per_key_effect(&self) -> Option<&PerKeyEffect> {
        None
    }
    async fn trigger_key_reactive(&mut self, _keys: &[KeyId], _duration: f32) -> Result<()> {
        Err(not_on_the_apex_3("Reactive keys"))
    }
    async fn apply_per_key_effect_with_brightness(&mut self, _brightness: f32) -> Result<()> {
        Err(not_on_the_apex_3("Per-key effects"))
    }
    async fn convert_per_key_to_zones(&mut self, _effect: &PerKeyEffect) -> Result<()> {
        Err(not_on_the_apex_3("Per-key effects"))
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_zones_repeat_the_last_colour() {
        let Apex3Command::Colors(zones) = Apex3::colors_frame(&[Color::RED, Color::BLUE]) else {
            panic!("a colour frame");
        };
        assert_eq!(zones[0], Color::RED);
        assert!(zones[1..].iter().all(|&c| c == Color::BLUE));
        let Apex3Command::Colors(zones) = Apex3::colors_frame(&[]) else {
            panic!("a colour frame");
        };
        assert!(zones.iter().all(|&c| c == Color::BLACK));
    }
}
