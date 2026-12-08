//! Keyboard device support (Apex series).

// The product lines, one module per generation where there are several, and the on-board protocols they speak.
pub mod apex_3;
pub mod apex_7;
pub mod apex_m;
pub mod apex_pro;
pub mod models;
pub mod oled;
pub mod protocol;

// Shared by every keyboard that has on-board profiles.
pub mod backup;
pub mod io_gate;
pub mod macros;
pub mod mappings;
pub mod onboard;

use super::diagnostics::{HidOperation, with_global_diagnostics};
use super::hid_reports::{
    BrightnessCommand, CommandCode, HidDeviceType, HidReportBuilder, MappingEntry, MappingLayer, MappingProtocol,
    MappingReadAnswer, MappingReadCommand, MappingWriteCommand, MetaMaskCommand, PerKeyRgbBuilder, PerKeyRgbCommand,
    ProfileChunkCommand, ProfileEraseCommand, ProfileSlotCommand, RgbZoneCommand,
};
use super::key_mapping::{KeyAddress, KeyId, KeyMapping, KeyMappingDatabase};
use super::zone_mapping::{ZoneEffect, ZoneFallback, ZoneMapping as ZoneMap};
use super::{Device, DeviceInfo, DeviceType, product_ids, write_padded_report, zone_count_for_product_id};
use crate::rgb::{Color, PerKeyEffect, PerKeyRgbController};
use crate::{Error, Result};
use async_trait::async_trait;
use hidapi::HidDevice;
use parking_lot::Mutex;
use std::sync::Arc;

/// The time GG waits between two commands of a profile write
/// (`time-between-commands-onboard-override` in GG's device specification).
const TIME_BETWEEN_COMMANDS: std::time::Duration = std::time::Duration::from_millis(13);

/// Trait for keyboard-specific functionality.
#[async_trait]
pub trait Keyboard: Device {
    /// Set the entire keyboard to a single color.
    async fn set_color(&mut self, _color: Color) -> Result<()> {
        Err(Error::DeviceCommunication(
            "set_color is not supported for this keyboard".to_string(),
        ))
    }

    /// Set colors for individual zones.
    async fn set_zone_colors(&mut self, _colors: &[Color]) -> Result<()> {
        Ok(())
    }

    /// Get the number of RGB zones.
    fn zone_count(&self) -> usize {
        0
    }

    /// Number of independently controllable zones in the lighting writer.
    fn lighting_zone_count(&self) -> usize {
        self.zone_count()
    }

    /// Set keyboard brightness (0-100).
    async fn set_brightness(&mut self, _brightness: u8) -> Result<()> {
        Ok(())
    }

    /// Apply the current RGB settings.
    async fn apply(&mut self) -> Result<()> {
        Ok(())
    }

    // === Per-Key RGB Control ===

    /// Check if per-key RGB key-mapping is available for this keyboard.
    ///
    /// ⚠️ **Experimental**: returning `true` means a HID key mapping exists, but the
    /// per-key protocol (`CommandCode::PerKeyRgb`, `0x23`) has not been confirmed on
    /// hardware. Calls to `set_key_color` / `set_key_colors` may be silently ignored by
    /// the device until the packet format is verified via USB capture.
    fn supports_per_key_rgb(&self) -> bool {
        false
    }

    /// Get the key mapping for this keyboard (if available).
    fn get_key_mapping(&self) -> Option<&KeyMapping> {
        None
    }

    /// Set RGB color for a specific key by logical key ID.
    async fn set_key_color(&mut self, _key_id: KeyId, _color: Color) -> Result<()> {
        Err(Error::DeviceCommunication("Per-key RGB not supported".to_string()))
    }

    /// Set RGB colors for multiple keys by logical key IDs.
    async fn set_key_colors(&mut self, _key_colors: &[(KeyId, Color)]) -> Result<()> {
        Ok(())
    }

    /// Set RGB color for a specific key by direct HID code address.
    async fn set_key_color_direct(&mut self, _address: KeyAddress, _color: Color) -> Result<()> {
        Ok(())
    }

    /// Set RGB colors for multiple keys by direct HID code addresses.
    async fn set_key_colors_direct(&mut self, _key_colors: &[(KeyAddress, Color)]) -> Result<()> {
        Ok(())
    }

    /// Set all keys to black (turn off per-key RGB).
    async fn clear_per_key_rgb(&mut self) -> Result<()> {
        Ok(())
    }

    /// Set a region of keys to the same color using HID codes.
    async fn set_key_region(&mut self, _start_hid: u8, _count: u8, _color: Color) -> Result<()> {
        Ok(())
    }

    // === Screen (OLED) ===

    /// Whether the keyboard carries a screen that can be written.
    fn has_screen(&self) -> bool {
        false
    }

    /// The byte order the screen of this keyboard takes.
    ///
    /// The legacy platform (the Apex 7) stores the picture row by row, the
    /// 2022/2024 one column by column.
    fn screen_layout(&self) -> crate::screen::BitmapLayout {
        crate::screen::BitmapLayout::Horizontal
    }

    /// Send one command byte to the keyboard, for the development tools.
    async fn write_raw_command(&mut self, _code: u8) -> Result<()> {
        Err(Error::DeviceCommunication(
            "this keyboard does not take raw commands".to_string(),
        ))
    }

    /// Draw a picture on the keyboard's screen.
    ///
    /// The picture is the 128x40 monochrome bitmap of [`crate::screen::ScreenBitmap`]. The slot names
    /// the on-board profile the picture belongs to: the screens of the Apex keyboards live inside their
    /// profile, so the picture goes into a slot that is written back and deployed.
    async fn write_screen(&mut self, _bitmap: &crate::screen::ScreenBitmap, _slot: u8) -> Result<()> {
        Err(Error::DeviceCommunication(
            "this keyboard has no screen that can be written".to_string(),
        ))
    }

    /// Draw a picture on the keyboard's screen the way GG's screener does.
    ///
    /// This is the GameSense path: the frame is `00 61 <640 bytes>` and the board takes the whole
    /// panel for it. The picture of the profile ([`Keyboard::write_screen`]) goes out with
    /// `00 65` instead, and the board paints its own status bar over the top of it.
    async fn write_screen_gamesense(&mut self, _bitmap: &crate::screen::ScreenBitmap) -> Result<()> {
        Err(Error::DeviceCommunication(
            "this keyboard has no GameSense screen write".to_string(),
        ))
    }

    /// Give the screen back to the keyboard: it shows its own picture again (profile name, status bar,
    /// the config's image) instead of the last GameSense frame. GG's `disable_gamesense_oled`.
    async fn release_screen(&mut self) -> Result<()> {
        Err(Error::DeviceCommunication(
            "giving the screen back is not known for this keyboard".to_string(),
        ))
    }

    // === Zone-based RGB Fallback ===

    /// Get zone mapping information for this keyboard.
    fn get_zone_mapping(&self) -> Option<&ZoneMap> {
        None
    }

    /// Set zone-based RGB effect as fallback.
    async fn set_zone_effect(&mut self, _effect: ZoneEffect) -> Result<()> {
        Ok(())
    }

    /// Simulate per-key effect using zone-based fallback.
    async fn simulate_per_key_with_zones(&mut self, _key_colors: &[(KeyId, Color)]) -> Result<()> {
        Ok(())
    }

    /// Enhanced zone-based RGB with retry logic.
    async fn set_zone_colors_with_retry(&mut self, _colors: &[Color], _max_retries: usize) -> Result<()> {
        Ok(())
    }

    /// Test zone connectivity and reliability.
    async fn test_zone_reliability(&mut self) -> Result<Vec<bool>> {
        Err(Error::from(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "test_zone_reliability is not supported for this keyboard",
        )))
    }

    // === Per-Key RGB Effect Support ===

    /// Check if per-key RGB effects are supported.
    fn supports_per_key_effects(&self) -> bool {
        false
    }

    /// Set per-key RGB effect.
    async fn set_per_key_effect(&mut self, _effect: PerKeyEffect) -> Result<()> {
        Ok(())
    }

    /// Get current per-key RGB effect (if available).
    fn get_per_key_effect(&self) -> Option<&PerKeyEffect> {
        None
    }

    /// Trigger reactive effect for specific keys.
    async fn trigger_key_reactive(&mut self, _keys: &[KeyId], _duration: f32) -> Result<()> {
        Ok(())
    }

    /// Apply per-key effect with brightness control.
    async fn apply_per_key_effect_with_brightness(&mut self, _brightness: f32) -> Result<()> {
        Ok(())
    }

    /// Convert per-key effect to zone-based fallback.
    async fn convert_per_key_to_zones(&mut self, _effect: &PerKeyEffect) -> Result<()> {
        Ok(())
    }

    // === Performance Optimization ===

    /// Get current performance statistics for RGB operations.
    fn get_rgb_performance_stats(&self) -> Option<&crate::performance::PerformanceStats> {
        None
    }

    /// Get optimal frame time for current adaptive refresh rate.
    fn get_optimal_frame_time(&self) -> Option<std::time::Duration> {
        None
    }

    /// Force cleanup of performance caches.
    fn cleanup_rgb_caches(&mut self) {}

    /// Enable/disable performance optimizations.
    fn set_performance_optimization(&mut self, _enabled: bool) {}

    /// Read current actuation point setting from keyboard (if supported).
    ///
    /// **NOTE**: This is currently a placeholder. The HID command to read
    /// actuation settings has not yet been discovered. This function always
    /// returns an error indicating the feature is not implemented.
    ///
    /// Returns actuation point in 0.1mm units (e.g., 4 = 0.4mm, 36 = 3.6mm).
    fn read_actuation_point(&mut self) -> Result<u8> {
        Err(Error::DeviceCommunication(
            "Reading actuation point not implemented".to_string(),
        ))
    }

    /// Set actuation point for adjustable actuation keyboards (if supported).
    ///
    /// Value is in 0.1mm increments (e.g. 4 = 0.4mm, 36 = 3.6mm).
    /// Returns an error if the keyboard doesn't support adjustable actuation.
    fn set_actuation_point(&mut self, _value: u8) -> Result<()> {
        Err(Error::DeviceCommunication(
            "Setting actuation point not supported".to_string(),
        ))
    }

    /// Set actuation point for adjustable actuation keyboards in millimeters (if supported).
    ///
    /// Value is in millimeters with precision limited to 0.1mm increments.
    /// Returns an error if the keyboard doesn't support adjustable actuation.
    fn set_actuation_point_mm(&mut self, _mm: f32) -> Result<()> {
        Err(Error::DeviceCommunication(
            "Setting actuation point not supported".to_string(),
        ))
    }

    /// [EXPERIMENTAL] Send a live analog-key setting (actuation, release mode, rapid trigger, rapid tap). Only the
    /// wired Apex Pro TKL 2023 (`0x1628`) defines these; other keyboards return an error. Returns the board's answer,
    /// if any.
    fn send_analog_setting(&mut self, _setting: &apex_pro::tkl_2023::AnalogSetting) -> Result<Option<Vec<u8>>> {
        Err(Error::DeviceCommunication(
            "live analog-key settings are not supported by this keyboard".to_string(),
        ))
    }

    /// [EXPERIMENTAL] One display command of the 2022-firmware boards (leave direct mode, OLED write, on-board OLED
    /// image, OLED reset). The wired Apex Pro TKL 2023 (`0x1628`) only; other keyboards return an error.
    fn send_display_command(
        &mut self,
        _command: crate::devices::hid_reports::Apex2022DisplayCommand<'_>,
    ) -> Result<()> {
        Err(Error::DeviceCommunication(
            "these display commands are not supported by this keyboard".to_string(),
        ))
    }

    /// [EXPERIMENTAL] The wired Apex Pro TKL 2023 driver behind this keyboard, for its device queries and settings
    /// (`opengg device`); `None` for every other keyboard, and for any keyboard off the whitelist outside unsafe
    /// mode. A wrapper (`whitelist::Untested`) must never forward this call: the driver it returns skips the
    /// wrapper's per-method refusals.
    fn gen3_device(&mut self) -> Option<&mut apex_pro::tkl_2023::ApexProTkl2023> {
        None
    }

    /// Read-only Gen3 on-board profile read of one slot (0-4). The wired Apex Pro TKL 2023 (`0x1628`) and, untested,
    /// the 2024 TKLs; other keyboards return an error.
    fn read_gen3_profile(&mut self, _slot: u8) -> Result<apex_pro::tkl_2023::Gen3ProfileRead> {
        Err(Error::DeviceCommunication(
            "the Gen3 on-board profile read is not supported by this keyboard".to_string(),
        ))
    }

    // === On-board profiles ===

    /// The on-board profile protocol this keyboard speaks, as the family codec that can read and write
    /// its bytes. `None` (the default) says this keyboard has no on-board profile protocol.
    ///
    /// A codec is a family-wide, device-free value: it decodes, encodes and reports payloads, and names
    /// the slots. A keyboard that carries a protocol overrides this with its family's codec, which
    /// [`onboard::codecs`](crate::devices::keyboards::onboard::codecs) also lists for file-only commands.
    fn onboard_codec(&self) -> Option<&'static dyn crate::devices::keyboards::onboard::OnboardProfileCodec> {
        None
    }

    /// Hold through all reads/writes/read-back of one operation, not just individual packets.
    fn begin_onboard_transaction(&self) -> Result<io_gate::DeviceIoGuard<'_>> {
        Err(Error::DeviceCommunication(
            "exclusive on-board transactions are not supported".to_string(),
        ))
    }

    /// Whether this keyboard answers the on-board profile protocol: whether [`Self::onboard_codec`] answers.
    fn supports_onboard_profile(&self) -> bool {
        self.onboard_codec().is_some()
    }

    /// Read one on-board profile slot (0-based; [`OnboardProfileCodec::slot_for_config`](crate::devices::keyboards::onboard::OnboardProfileCodec::slot_for_config)
    /// is what maps GG's config number to it). Keyboards that do not carry the protocol return an error.
    async fn read_onboard_profile(&self, _profile: u8) -> Result<crate::devices::keyboards::onboard::ProfileImage> {
        Err(Error::DeviceCommunication(
            "on-board profile read is not supported by this keyboard".to_string(),
        ))
    }

    /// The layout and region the keyboard holds (`f4`, read-only), inside the caller's on-board transaction.
    /// `None` when the keyboard answers nothing that reads as a layout; an error for keyboards without it.
    fn board_layout(&self) -> Result<Option<apex_pro::gen3::editor::BoardLayout>> {
        Err(Error::DeviceCommunication(
            "the layout query is not supported by this keyboard".to_string(),
        ))
    }

    /// Read `pulls` resource-buffer windows of one on-board profile slot (0-based). The default (12)
    /// covers the legacy payload; a backup asks for the whole region (40) and for schema `0x000F`,
    /// whose checksum sits past the twelfth window. Read-only, like [`Self::read_onboard_profile`].
    async fn read_onboard_profile_region(
        &self,
        _profile: u8,
        _pulls: usize,
    ) -> Result<crate::devices::keyboards::onboard::ProfileImage> {
        Err(Error::DeviceCommunication(
            "on-board profile region read is not supported by this keyboard".to_string(),
        ))
    }

    /// Restore one verified backup image into one slot **without deploying it**. This is the separate,
    /// restricted write path of the GUI restore: it accepts only the observed Apex Pro 2024 schema
    /// `0x000F` full region, and the caller must have verified the image against a manifest SHA-256.
    async fn restore_onboard_profile_region(
        &self,
        _profile: u8,
        _region: &[u8],
    ) -> Result<crate::devices::keyboards::onboard::WriteStats> {
        Err(Error::DeviceCommunication(
            "on-board profile restore is not supported by this keyboard".to_string(),
        ))
    }

    /// [EXPERIMENTAL] Send a checked Apex Pro 2024 canary into its slot without deploying it (see
    /// [`apex_pro::gen3::editor`]). Only the Apex Pro 2024 answers.
    async fn canary_write_onboard(
        &self,
        _plan: &apex_pro::gen3::editor::CanaryPlan,
    ) -> Result<crate::devices::keyboards::onboard::WriteStats> {
        Err(Error::DeviceCommunication(
            "the on-board canary is not supported by this keyboard".to_string(),
        ))
    }

    /// [EXPERIMENTAL] Deploy a slot a canary journal allows (see [`apex_pro::gen3::editor::deploy_proof`]).
    async fn canary_deploy_onboard(&self, _proof: &apex_pro::gen3::editor::DeployProof) -> Result<()> {
        Err(Error::DeviceCommunication(
            "the on-board canary is not supported by this keyboard".to_string(),
        ))
    }

    /// Write one on-board profile slot (0-based) with `payload` bytes: the frames come
    /// from the keyboard's own codec ([`OnboardProfileCodec::write_plan`]), and the keyboard ends the write
    /// with the profile deploy frame (0x89). **This changes the keyboard's stored profile and makes it run
    /// the slot written.** Keyboards without a known write sequence return an error.
    async fn write_onboard_profile(
        &self,
        _profile: u8,
        _payload: &[u8],
    ) -> Result<crate::devices::keyboards::onboard::WriteStats> {
        Err(Error::DeviceCommunication(
            "on-board profile write is not supported by this keyboard".to_string(),
        ))
    }

    /// Make the keyboard run one on-board profile slot (0-based): GG's profile deploy frame (0x89), the
    /// `1-based` profile id on the wire. **This changes what the keyboard is running right now.** Keyboards
    /// that do not answer the frame return an error.
    async fn load_onboard_profile(&self, _profile: u8) -> Result<()> {
        Err(Error::DeviceCommunication(
            "on-board profile deploy is not supported by this keyboard".to_string(),
        ))
    }

    /// Write the live key bindings of one layer to the keyboard.
    ///
    /// The bindings live on the device until it is reset: they are what the session works with, and they
    /// do not touch the on-board profile. GG writes a layer in as many frames as it takes
    /// (`base_apex_legacy`, `base_apex_2022_wired`), each frame naming the keys it carries.
    ///
    /// The entries are the ones of the whole table of the keyboard, in the order the frames carry them:
    /// the HID codes ascending. Use
    /// [`mappings::live_entries`](crate::devices::keyboards::mappings::live_entries) to build them.
    ///
    /// # Errors
    ///
    /// Returns an error when the key table of the keyboard is unknown, or when the device refuses a
    /// frame. Nothing is sent before the table of the keyboard is known.
    async fn write_live_mappings(&self, _bindings: &mappings::LiveBindings) -> Result<()> {
        Err(Error::DeviceCommunication(
            "live key bindings are not supported by this keyboard".to_string(),
        ))
    }

    /// Read the live key bindings of a layer from the keyboard.
    ///
    /// The request is GG's own frame: `00 E3 <layer> <count> [hid 00 00 00 00]` on the legacy Apex
    /// family, `00 B6` on the 2022+ one. Where the answer comes from is not established: the legacy
    /// family gives it a one-byte header, which suggests it arrives on the interrupt endpoint behind
    /// its report number, while the 2022+ family declares it as the answer of the feature report
    /// itself. Both are tried, and what arrives is reported.
    ///
    /// # Errors
    ///
    /// Returns an error when the key table of the keyboard is unknown, or when no answer arrives.
    fn read_live_mappings(&self, _layer: MappingLayer) -> Result<Vec<MappingEntry>> {
        Err(Error::DeviceCommunication(
            "live key bindings cannot be read from this keyboard".to_string(),
        ))
    }

    /// The raw answers of a live mapping read, as the keyboard sent them.
    ///
    /// A probe: where the answer of a read comes from is not established, so this returns what
    /// arrived, labelled with the transport it arrived on. Each answer is the bytes of the transport
    /// behind the report number.
    fn probe_live_mappings(&self, _layer: MappingLayer) -> Result<Vec<(String, Vec<u8>)>> {
        Err(Error::DeviceCommunication(
            "this keyboard cannot be probed for its key bindings".to_string(),
        ))
    }

    /// Push the on-board profile of the 2022+ family, the way GG does.
    ///
    /// GG holds the configuration of a profile and pushes the whole blob whenever a setting changes; the
    /// keyboard is never read back. This is that push: the slot is erased, the chunks go in, the profile is
    /// validated and the slot is deployed ase_apex_2022_wired).
    ///
    /// The blob is what the application holds, and it replaces everything the keyboard stored: a profile
    /// built from a configuration older than the one the keyboard runs takes the older settings with it.
    /// That is the trade GG makes as well.
    async fn push_profile(&self, _slot: u8, _blob: &[u8]) -> Result<()> {
        Err(Error::DeviceCommunication(
            "the on-board profile of this keyboard cannot be written".to_string(),
        ))
    }

    /// The raw answers of a read of the on-board profile, as the keyboard sent them.
    ///
    /// A probe: the 2022+ family pulls its profile with `00 83 01 <file> <size> <offset>` and this
    /// returns whatever came back, labelled with the transport it came on. The legacy family reads its
    /// profile with [`Self::read_onboard_profile`], which is a different protocol.
    fn probe_onboard_profile(&self, _slot: u8) -> Result<Vec<(String, Vec<u8>)>> {
        Err(Error::DeviceCommunication(
            "this keyboard cannot be probed for its on-board profile".to_string(),
        ))
    }

    /// Read the on-board profile of the 2022+ family and hand it back as the bytes of the blob.
    ///
    /// The request is GG's own: `00 83 01 <file> <size u16> <offset u32>`, one frame per chunk of 500
    /// bytes (`base_apex_2022_wired`, `flashfs-read-payload`). The answer carries the chunk behind a
    /// three-byte header (`read-chunks-byte-specifiers` gives the start index), so the payload of the
    /// answer starts at its byte three.
    ///
    /// # Errors
    ///
    /// Returns an error when the keyboard does not answer, or when the answer does not hold the schema
    /// word the profile starts with.
    async fn read_profile_blob(&self, _slot: u8) -> Result<Vec<u8>> {
        Err(Error::DeviceCommunication(
            "the on-board profile of this keyboard cannot be read".to_string(),
        ))
    }

    /// Write the on-board profile of the 2022+ family.
    ///
    /// The frames are GG's own: the slot is erased, the chunks go in, the profile is validated and the
    /// slot is deployed (`base_apex_2022_wired`).
    ///
    /// **The keyboard has to give the profile back first.** The project never writes a profile that was
    /// not read from the board: a blob built from anything else replaces every other setting of the
    /// keyboard. So `base` is the blob the board gave back and `blob` the one to write; the board is read
    /// again and the write is refused when it does not give `base` back any more.
    async fn patch_profile(&self, _slot: u8, _base: &[u8], _blob: &[u8]) -> Result<()> {
        Err(Error::DeviceCommunication(
            "the on-board profile of this keyboard cannot be written".to_string(),
        ))
    }
}

/// Generic SteelSeries keyboard implementation.
pub struct GenericKeyboard {
    info: DeviceInfo,
    device: Option<Arc<Mutex<HidDevice>>>,
    io_gate: Arc<io_gate::DeviceIoGate>,
    zone_count: usize,
    report_builder: HidReportBuilder,
    key_mapping: Option<KeyMapping>,
    zone_fallback: ZoneFallback,
    zone_mapping: Option<ZoneMap>,
    per_key_controller: Option<PerKeyRgbController>,
    zone_color_buffer: Vec<Color>,
    actuation_point_cache: Option<u8>,
}

impl GenericKeyboard {
    /// Create a new keyboard instance.
    pub fn new(info: DeviceInfo, device: HidDevice) -> Self {
        let zone_count = zone_count_for_product_id(info.product_id);

        let key_mapping = KeyMappingDatabase::new().get_mapping(info.product_id).cloned();

        if key_mapping.is_some() {
            tracing::debug!("Loaded key mapping for product ID 0x{:04x}", info.product_id);
        } else {
            // Not every model carries a key mapping: the per-key path is
            // closed for it, and that is a note, not a problem.
            tracing::debug!(
                "No key mapping available for product ID 0x{:04x} - per-key RGB disabled",
                info.product_id
            );
        }

        let zone_fallback = ZoneFallback::new();
        let zone_mapping = zone_fallback.get_mapping(info.product_id).cloned();

        if zone_mapping.is_some() {
            tracing::debug!("Loaded zone mapping for product ID 0x{:04x}", info.product_id);
        } else {
            tracing::debug!(
                "No zone mapping available for product ID 0x{:04x} - using basic zone fallback",
                info.product_id
            );
        }

        let per_key_controller = key_mapping.as_ref().map(|mapping| {
            tracing::debug!(
                "Initializing per-key RGB controller for product ID 0x{:04x}",
                info.product_id
            );
            PerKeyRgbController::new_with_performance(mapping.clone())
        });

        Self {
            io_gate: Arc::new(io_gate::DeviceIoGate::for_device(info.vendor_id, info.product_id)),
            info,
            device: Some(Arc::new(Mutex::new(device))),
            zone_count,
            report_builder: HidReportBuilder::new(HidDeviceType::Keyboard),
            key_mapping,
            zone_fallback,
            zone_mapping,
            per_key_controller,
            zone_color_buffer: Vec::with_capacity(zone_count),
            actuation_point_cache: None,
        }
    }

    /// Create without a HID device handle (for wireless raw-only mode).
    pub fn new_without_device(info: DeviceInfo) -> Self {
        let zone_count = zone_count_for_product_id(info.product_id);
        let key_mapping = KeyMappingDatabase::new().get_mapping(info.product_id).cloned();
        let zone_fallback = ZoneFallback::new();
        let zone_mapping = zone_fallback.get_mapping(info.product_id).cloned();
        let per_key_controller = key_mapping
            .as_ref()
            .map(|mapping| PerKeyRgbController::new_with_performance(mapping.clone()));

        Self {
            io_gate: Arc::new(io_gate::DeviceIoGate::for_device(info.vendor_id, info.product_id)),
            info,
            device: None,
            zone_count,
            report_builder: HidReportBuilder::new(HidDeviceType::Keyboard),
            key_mapping,
            zone_fallback,
            zone_mapping,
            per_key_controller,
            zone_color_buffer: Vec::with_capacity(zone_count),
            actuation_point_cache: None,
        }
    }

    // Packet I/O on the collection this keyboard already owns.
    pub(crate) fn connected_device(&self) -> Result<&Arc<Mutex<HidDevice>>> {
        self.device
            .as_ref()
            .ok_or(Error::DeviceCommunication("Device not connected".to_string()))
    }

    /// Send a HID report to the keyboard synchronously (blocking).
    fn send_report(&mut self, data: &[u8]) -> Result<()> {
        self.connected_device()?;
        let _lease = self.io_gate.acquire()?;
        use tracing::debug;

        with_global_diagnostics(|diag| {
            if !diag.validate_report_structure(data) {
                debug!("HID report validation failed, sending anyway");
            }
        });

        debug!("Sending HID report ({} bytes): {:02x?}", data.len(), data);

        let device = self.connected_device()?.lock();

        // `data` is builder output, report ID first: prepending another shifted every command by one byte, so
        // the board read `00` as the command (fix from upstream, 2026-10-25).
        let result = if let Some(result) = with_global_diagnostics(|diag| {
            diag.record_timed_operation(HidOperation::Send, data, || {
                write_padded_report(&device, data, 65, false)
            })
        }) {
            result
        } else {
            write_padded_report(&device, data, 65, false)
        };

        if result.is_ok() {
            debug!("HID report sent successfully");
        } else if let Err(e) = &result {
            debug!("HID report failed: {:?}", e);
        }

        result
    }

    /// Send a HID report to the keyboard asynchronously (non-blocking).
    ///
    /// Offloads the blocking hidapi write to `spawn_blocking` so the tokio
    /// worker thread is not stalled during HID I/O.
    /// Build and send a HID command report to the keyboard asynchronously.
    async fn send_command_async<C: crate::devices::HidCommand>(&self, command: C) -> Result<()> {
        let mut buffer = [0u8; crate::devices::KEYBOARD_REPORT_SIZE];
        let size = self.report_builder.build_report(command, &mut buffer)?;
        self.send_report_async(&buffer[..size]).await
    }

    async fn send_report_async(&self, data: &[u8]) -> Result<()> {
        use tracing::debug;

        with_global_diagnostics(|diag| {
            if !diag.validate_report_structure(data) {
                debug!("HID report validation failed, sending anyway");
            }
        });

        debug!("Sending HID report ({} bytes): {:02x?}", data.len(), data);

        let device = self.connected_device()?.clone();

        let data = data.to_vec();
        let gate = self.io_gate.clone();

        let result = tokio::task::spawn_blocking(move || {
            let _lease = gate.acquire()?;
            let device = device.lock();

            // As `send_report`: the report ID is already the first byte of `data`.
            if let Some(result) = with_global_diagnostics(|diag| {
                diag.record_timed_operation(HidOperation::Send, &data, || {
                    write_padded_report(&device, &data, 65, false)
                })
            }) {
                result
            } else {
                write_padded_report(&device, &data, 65, false)
            }
        })
        .await
        .map_err(|e| {
            if e.is_cancelled() {
                Error::DeviceCommunication(format!("HID write task was cancelled: {}", e))
            } else {
                Error::DeviceCommunication(format!("HID write task failed: {}", e))
            }
        })?;

        match &result {
            Ok(_) => debug!("HID report sent successfully"),
            Err(e) => debug!("HID report failed: {:?}", e),
        }

        result
    }

    /// Send a HID feature report of arbitrary size (the Apex 2023 direct-mode packets): hidapi's
    /// `send_feature_report`, i.e. the kernel's `HIDIOCSFEATURE` on Linux, on the handle the device
    /// manager opened.
    ///
    /// `[EXPERIMENTAL]` - **needs a hardware test on the wired Apex Pro TKL 2023 (`0x1628`)**: if that
    /// board ignores frames sent on the collection discovery opened, its interface-1 control collection has
    /// to be opened as a device of its own.
    #[cfg(unix)]
    pub fn send_feature(&self, data: &[u8], report_len: usize) -> Result<()> {
        self.connected_device()?;
        let _lease = self.io_gate.acquire()?;
        let device = self.connected_device()?;
        let report = {
            let mut report = vec![0u8; report_len.max(1)];
            let copy_len = data.len().min(report.len());
            report[..copy_len].copy_from_slice(&data[..copy_len]);
            report
        };
        let device = device.lock();
        device
            .send_feature_report(&report)
            .map_err(|e| Error::DeviceCommunication(e.to_string()))
    }

    #[cfg(not(unix))]
    pub fn send_feature(&self, data: &[u8], _report_len: usize) -> Result<()> {
        self.connected_device()?;
        let _lease = self.io_gate.acquire()?;
        let device = self.connected_device()?.lock();

        device
            .send_feature_report(data)
            .map_err(|e| Error::DeviceCommunication(e.to_string()))
    }

    async fn send_zone_buffer_async(&mut self) -> Result<()> {
        // Wireless keyboards (e.g. Apex Pro TKL 2023 Wireless, PID 0x1632) don't
        // support the 0xFF "all zones" selector. Send per-zone commands instead,
        // with zone indices starting at 1.
        if self.info.product_id == super::product_ids::APEX_PRO_TKL_2023_WIRELESS
            || self.info.product_id == super::product_ids::APEX_PRO_TKL_2023_WIRELESS_2
        {
            for i in 0..self.zone_color_buffer.len() {
                let color = self.zone_color_buffer[i];
                let zone_index = (i + 1) as u8; // zones start at 1, not 0
                self.send_command_async(RgbZoneCommand::new_specific_zone(zone_index, color))
                    .await?;
            }
            return Ok(());
        }

        self.send_command_async(RgbZoneCommand::new_all_zones(&self.zone_color_buffer))
            .await
    }

    /// Send one output report on this keyboard's collection (`SET_REPORT wValue 0x0200`).
    pub(crate) fn write_profile_packet(&self, data: &[u8]) -> Result<()> {
        self.connected_device()?;
        let _lease = self.io_gate.acquire()?;
        let device = self.connected_device()?.lock();
        let written = device
            .write(data)
            .map_err(|e| Error::DeviceCommunication(format!("output report write: {e}")))?;
        if written != data.len() {
            return Err(Error::DeviceCommunication(format!(
                "output report write accepted {written} of {} bytes",
                data.len()
            )));
        }
        Ok(())
    }

    /// Read one feature report from this keyboard's collection (`GET_REPORT wValue 0x0300`).
    pub(crate) fn read_profile_feature_packet(&self, report_id: u8, len: usize) -> Result<Vec<u8>> {
        self.connected_device()?;
        let _lease = self.io_gate.acquire()?;
        if len < 2 {
            return Err(Error::DeviceCommunication(format!(
                "feature report size {len} cannot hold a report ID byte and any data"
            )));
        }
        let mut report = vec![report_id; len];
        let device = self.connected_device()?.lock();
        let received = device
            .get_feature_report(&mut report)
            .map_err(|e| Error::DeviceCommunication(format!("feature report read: {e}")))?;
        report.truncate(received.min(len));
        Ok(report)
    }

    /// Read one interrupt-endpoint input report from this keyboard's collection, waiting up to
    /// `timeout_ms`.
    pub(crate) fn read_profile_input_packet(&self, len: usize, timeout_ms: u64) -> Result<Option<Vec<u8>>> {
        self.connected_device()?;
        let _lease = self.io_gate.acquire()?;
        let mut report = vec![0u8; len.max(1)];
        let poll_ms = i32::try_from(timeout_ms).unwrap_or(i32::MAX);
        let received = {
            let device = self.connected_device()?.lock();
            device
                .read_timeout(&mut report, poll_ms)
                .map_err(|e| Error::DeviceCommunication(format!("input report read: {e}")))?
        };
        if received == 0 {
            return Ok(None);
        }
        report.truncate(received);
        Ok(Some(report))
    }

    /// Update the cached actuation point value.
    ///
    /// This should be called by wrapper structs (like ApexProTkl2023) when they
    /// successfully set the actuation point, so that `read_actuation_point` can
    /// return the last known value.
    pub fn update_cached_actuation_point(&mut self, value: u8) {
        self.actuation_point_cache = Some(value);
    }
}

impl Device for GenericKeyboard {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    fn device_type(&self) -> DeviceType {
        DeviceType::Keyboard
    }

    fn initialize(&mut self) -> Result<()> {
        // No APPLY (0x09) here. While every report went out with a second report ID the board read it as `00` and
        // ignored it; sent as built, several of GG's specs call it `save_to_flash` (upstream, 2026-10-25).
        Ok(())
    }

    fn close(&mut self) -> Result<()> {
        self.device = None;
        Ok(())
    }

    fn is_connected(&self) -> bool {
        self.device.is_some()
    }

    fn send_raw(&mut self, data: &[u8]) -> Result<()> {
        self.send_report(data)
    }

    fn receive_raw(&mut self, buf: &mut [u8]) -> Result<usize> {
        self.connected_device()?;
        let _lease = self.io_gate.acquire()?;
        let device = self.connected_device()?.lock();

        if let Some(result) = with_global_diagnostics(|diag| {
            diag.record_timed_operation(HidOperation::Receive, &[], || {
                let len = device.read(buf)?;
                Ok((len, buf[..len].to_vec()))
            })
        }) {
            result.map(|(len, _data)| len)
        } else {
            let len = device.read(buf)?;
            Ok(len)
        }
    }
}

impl GenericKeyboard {
    /// Keep the unqualified live keybind path closed before constructing or sending any frames.
    pub(crate) fn ensure_live_mapping_write_allowed(product_id: u16) -> Result<()> {
        if product_id == product_ids::APEX_PRO_2024 {
            return Err(Error::Profile(
                "Apex Pro 2024 live keybind writes are disabled pending hardware qualification".to_string(),
            ));
        }
        Ok(())
    }

    /// Write the live key bindings of one layer, in the frames the family of the keyboard sends them in.
    fn write_layer(&self, family: &mappings::Family, layer: MappingLayer, entries: &[MappingEntry]) -> Result<()> {
        let protocol = family.protocol();
        let report_len = family.feature_report_size();
        // The layer of the second actuation point is carried by the analog keys only.
        let wanted = if layer == MappingLayer::SecondActuation {
            family.analog_hids().len()
        } else {
            family.live_hids().len()
        };
        if entries.len() != wanted {
            return Err(Error::InvalidConfig(format!(
                "the live table of a 0x{:04x} keyboard holds {wanted} entries, {} given",
                self.info.product_id,
                entries.len()
            )));
        }
        for frame in mappings::frames(protocol, report_len, entries) {
            let command = MappingWriteCommand {
                protocol,
                report_len,
                layer,
                entries: frame,
            };
            let mut buffer = vec![0u8; report_len];
            let size = self.report_builder.build_report(command, &mut buffer)?;
            self.send_feature(&buffer, size)?;
        }
        Ok(())
    }

    /// The binding family of the keyboard, when this crate knows its key table.
    /// The chunks of a profile go into the file of its slot, one feature report per 500 bytes.
    ///
    /// GG tells the keyboard how long it has to wait between two commands
    /// (`time-between-commands-onboard-override`, 13 ms) through its own configuration channel. That
    /// channel belongs to GG's engine and is not part of the HID traffic, so the same time is waited
    /// between the frames here.
    async fn write_profile_chunks(&self, file_id: u8, blob: &[u8]) -> Result<()> {
        use crate::devices::keyboards::apex_pro::tkl_2023::profile::{PROFILE_CHUNK_SIZE, PROFILE_CHUNKS};
        let family = self.binding_family()?;
        let report_len = family.feature_report_size();
        for chunk in 0..PROFILE_CHUNKS {
            let offset = chunk * PROFILE_CHUNK_SIZE;
            let data = &blob[offset..offset + PROFILE_CHUNK_SIZE];
            let command = ProfileChunkCommand {
                file: file_id,
                offset: offset as u16,
                data,
            };
            let mut buffer = vec![0u8; report_len];
            let size = self.report_builder.build_report(command, &mut buffer)?;
            self.send_feature(&buffer, size)?;
            tokio::time::sleep(TIME_BETWEEN_COMMANDS).await;
        }
        Ok(())
    }

    fn binding_family(&self) -> Result<mappings::Family> {
        mappings::Family::for_product(self.info.product_id).ok_or_else(|| {
            Error::DeviceCommunication(format!(
                "the key table of the keyboard 0x{:04x} is unknown, so its bindings cannot be written",
                self.info.product_id
            ))
        })
    }

    fn compute_average_color(&self, key_colors: &[(KeyId, Color)]) -> Color {
        if key_colors.is_empty() {
            return Color::BLACK;
        }

        let (total_r, total_g, total_b) = key_colors.iter().fold((0u32, 0u32, 0u32), |(r, g, b), (_, color)| {
            (r + color.r as u32, g + color.g as u32, b + color.b as u32)
        });

        let count = key_colors.len() as u32;
        Color::new(
            (total_r / count) as u8,
            (total_g / count) as u8,
            (total_b / count) as u8,
        )
    }
}

#[async_trait]
impl Keyboard for GenericKeyboard {
    /// The on-board profile protocol this keyboard speaks.
    ///
    /// The legacy platform's keyboards speak it: the Apex 7 family (`0x1612`, `0x1618`, `0x1652`) with
    /// the payload layout of the Apex 7, the Apex Pro family (`0x1610`, `0x1614`, `0x1640`) with its own.
    /// The two families share the frames and not the layout, so the codec is the family's.
    fn onboard_codec(&self) -> Option<&'static dyn crate::devices::keyboards::onboard::OnboardProfileCodec> {
        match self.info.product_id {
            product_ids::APEX_7 | product_ids::APEX_7_TKL | product_ids::APEX_7_2024 => {
                Some(&crate::devices::keyboards::protocol::macho::profile::Apex7Onboard)
            }
            product_ids::APEX_PRO | product_ids::APEX_PRO_TKL | product_ids::APEX_PRO_2024 => {
                Some(&crate::devices::keyboards::protocol::macho::profile::ApexProOnboard)
            }
            _ => None,
        }
    }

    fn begin_onboard_transaction(&self) -> Result<io_gate::DeviceIoGuard<'_>> {
        self.connected_device()?;
        self.io_gate.acquire()
    }

    /// Read one on-board profile slot (0-based).
    async fn read_onboard_profile(&self, profile: u8) -> Result<crate::devices::keyboards::onboard::ProfileImage> {
        self.read_profile(profile)
    }

    fn board_layout(&self) -> Result<Option<apex_pro::gen3::editor::BoardLayout>> {
        GenericKeyboard::board_layout(self)
    }

    /// Read `pulls` windows of one on-board profile slot (0-based).
    async fn read_onboard_profile_region(
        &self,
        profile: u8,
        pulls: usize,
    ) -> Result<crate::devices::keyboards::onboard::ProfileImage> {
        self.read_profile_region(profile, pulls)
    }

    /// Restore one verified backup image into one slot without deploying it.
    async fn restore_onboard_profile_region(
        &self,
        profile: u8,
        region: &[u8],
    ) -> Result<crate::devices::keyboards::onboard::WriteStats> {
        self.restore_profile_region(profile, region)
    }

    async fn canary_write_onboard(
        &self,
        plan: &apex_pro::gen3::editor::CanaryPlan,
    ) -> Result<crate::devices::keyboards::onboard::WriteStats> {
        self.canary_write_region(plan)
    }

    async fn canary_deploy_onboard(&self, proof: &apex_pro::gen3::editor::DeployProof) -> Result<()> {
        self.canary_deploy(proof)
    }

    /// Write one on-board profile slot (0-based) with `payload` bytes.
    async fn write_onboard_profile(
        &self,
        profile: u8,
        payload: &[u8],
    ) -> Result<crate::devices::keyboards::onboard::WriteStats> {
        self.write_profile(profile, payload)
    }

    /// Make the keyboard run a profile slot.
    async fn load_onboard_profile(&self, profile: u8) -> Result<()> {
        self.deploy_profile(profile)
    }

    async fn set_color(&mut self, color: Color) -> Result<()> {
        self.zone_color_buffer.clear();
        self.zone_color_buffer.resize(self.zone_count, color);
        self.send_zone_buffer_async().await
    }

    async fn set_zone_colors(&mut self, colors: &[Color]) -> Result<()> {
        self.zone_color_buffer.clear();
        let len = colors.len().min(self.zone_count);
        self.zone_color_buffer.extend_from_slice(&colors[..len]);

        while self.zone_color_buffer.len() < self.zone_count {
            self.zone_color_buffer.push(Color::BLACK);
        }

        self.send_zone_buffer_async().await
    }

    fn zone_count(&self) -> usize {
        self.zone_count
    }

    async fn set_brightness(&mut self, brightness: u8) -> Result<()> {
        self.send_command_async(BrightnessCommand::new(brightness)).await
    }

    async fn apply(&mut self) -> Result<()> {
        // See `initialize`: APPLY would be a flash save now that it arrives as sent.
        Ok(())
    }

    /// Write the live key bindings of the layers, and the bitmap of the keys the META layer binds.
    ///
    /// The frames are the ones GG's own device specification builds: the legacy family sends 95 entries in
    /// its first frame and the rest in a second one, the 2022+ family fills the feature report. The layers
    /// go in GG's order and the bitmap follows them.
    async fn write_live_mappings(&self, bindings: &mappings::LiveBindings) -> Result<()> {
        Self::ensure_live_mapping_write_allowed(self.info.product_id)?;
        let family = self.binding_family()?;
        self.write_layer(&family, MappingLayer::Base, &bindings.base)?;
        self.write_layer(&family, MappingLayer::Meta, &bindings.meta)?;
        if let Some(entries) = &bindings.second_actuation {
            self.write_layer(&family, MappingLayer::SecondActuation, entries)?;
        }
        // The bitmap of the keys the META layer binds.
        let strict = family.protocol() == MappingProtocol::Generation2022;
        let mask = mappings::meta_mask(&bindings.meta, strict);
        let command = MetaMaskCommand {
            command: family.protocol().meta_mask_command(),
            mask: &mask,
        };
        self.send_command_async(command).await
    }

    /// Read the live key bindings of a layer, trying the transports the answer may come with.
    ///
    /// The legacy family gives the answer a one-byte header, which suggests it arrives on the interrupt
    /// endpoint behind its report number; the 2022+ family declares it as the answer of the feature
    /// report itself. Both are tried, the feature report first.
    fn read_live_mappings(&self, layer: MappingLayer) -> Result<Vec<MappingEntry>> {
        let family = self.binding_family()?;
        let protocol = family.protocol();
        let wanted = family.live_hids().len();
        let mut entries: Vec<MappingEntry> = Vec::with_capacity(wanted);
        let mut failures: Vec<String> = Vec::new();

        for (transport, answer) in self.probe_live_mappings(layer)? {
            match MappingReadAnswer::parse(&answer, protocol, wanted) {
                Ok(parsed) => {
                    tracing::debug!(
                        "the mapping read answered on the {transport} with {} entries",
                        parsed.entries.len()
                    );
                    entries.extend(parsed.entries);
                }
                Err(error) => failures.push(format!("{transport}: {error}")),
            }
        }
        if entries.len() >= wanted {
            entries.truncate(wanted);
            return Ok(entries);
        }
        Err(Error::DeviceCommunication(format!(
            "the keyboard did not answer the mapping read ({} entries of {wanted}; {})",
            entries.len(),
            failures.join("; ")
        )))
    }

    /// Read the on-board profile of the 2022+ family and hand it back as the bytes of the blob.
    ///
    /// The request is GG's own: `00 83 01 <file> <size u16> <offset u32>`, one frame per chunk of 500
    /// bytes (`base_apex_2022_wired`, `flashfs-read-payload`). The answer carries the chunk behind a
    /// three-byte header (`read-chunks-byte-specifiers` gives the start index), so the payload of the
    /// answer starts at its byte three.
    ///
    /// The schema word the profile starts with is `3` (`base_apex_2022_wired`: the profile schema is
    /// always `3`, the *device* schema is what the firmware version picks).
    async fn read_profile_blob(&self, slot: u8) -> Result<Vec<u8>> {
        use crate::devices::keyboards::apex_pro::tkl_2023::profile::{PROFILE_CHUNK_SIZE, PROFILE_CHUNKS};
        let family = self.binding_family()?;
        if family.protocol() != MappingProtocol::Generation2022 {
            return Err(Error::DeviceCommunication(
                "the on-board profile of this keyboard is read with another protocol".to_string(),
            ));
        }
        let report_len = family.feature_report_size();
        let file_id = 0x80 + slot;
        let mut blob = Vec::with_capacity(PROFILE_CHUNK_SIZE * PROFILE_CHUNKS);
        for chunk in 0..PROFILE_CHUNKS {
            let offset = chunk * PROFILE_CHUNK_SIZE;
            let mut request = vec![0u8; report_len];
            request[1] = 0x83;
            request[2] = 0x01;
            request[3] = file_id;
            request[4..6].copy_from_slice(&(PROFILE_CHUNK_SIZE as u16).to_le_bytes());
            request[6..10].copy_from_slice(&(offset as u32).to_le_bytes());
            self.send_feature(&request, report_len)?;

            // The answer carries the chunk behind three bytes.
            let answer = self
                .read_profile_feature_packet(0, report_len)
                .map_err(|e| Error::DeviceCommunication(format!("the profile pull was not answered: {e}")))?;
            if answer.len() < 3 + PROFILE_CHUNK_SIZE {
                return Err(Error::DeviceCommunication(format!(
                    "the answer of the profile pull holds {} bytes, a chunk needs {}",
                    answer.len(),
                    3 + PROFILE_CHUNK_SIZE
                )));
            }
            blob.extend_from_slice(&answer[3..3 + PROFILE_CHUNK_SIZE]);
        }
        // The profile starts with its schema word.
        if blob.len() < 4 || u32::from_le_bytes(blob[..4].try_into().unwrap_or([0; 4])) != 3 {
            return Err(Error::DeviceCommunication(
                "the answer of the profile pull does not start with the schema word 3".to_string(),
            ));
        }
        Ok(blob)
    }

    /// Write the on-board profile of the 2022+ family.
    ///
    /// The frames are GG's own: the slot is erased, the chunks go in, the profile is validated and the
    /// slot is deployed (`base_apex_2022_wired`).
    ///
    /// **The keyboard has to give the profile back first.** The project never writes a profile that was
    /// not read from the board: a blob built from anything else replaces every other setting of the
    /// keyboard. So the read runs first and refuses the write when the keyboard does not answer.
    async fn patch_profile(&self, slot: u8, base: &[u8], blob: &[u8]) -> Result<()> {
        let family = self.binding_family()?;
        if family.protocol() != MappingProtocol::Generation2022 {
            return Err(Error::DeviceCommunication(
                "the on-board profile of this keyboard is written with another protocol".to_string(),
            ));
        }
        // The rule of the project: no profile is written that the board did not give back.
        let current = self.read_profile_blob(slot).await?;
        if current != base {
            return Err(Error::DeviceCommunication(
                "the profile of the keyboard changed while it was being edited; the write was refused".to_string(),
            ));
        }
        if blob.len() != base.len() {
            return Err(Error::DeviceCommunication(format!(
                "the profile the board gave back holds {} bytes, the one to write holds {}",
                base.len(),
                blob.len()
            )));
        }
        let file_id = 0x80 + slot;

        // The slot is erased before the chunks go in.
        self.send_command_async(ProfileEraseCommand { file: file_id }).await?;

        self.write_profile_chunks(file_id, blob).await?;

        // The profile is validated, then the slot is deployed.
        self.send_command_async(ProfileSlotCommand {
            command: CommandCode::ProfileValidate,
            slot,
        })
        .await?;
        self.send_command_async(ProfileSlotCommand {
            command: CommandCode::ProfileDeploy,
            slot,
        })
        .await
    }

    /// The raw answers of a read of the on-board profile, as the keyboard sent them.
    ///
    /// A probe: the 2022+ family pulls its profile with `00 83 01 <file> <size u16> <offset u32>`, one frame per
    /// chunk of 500 bytes (`base_apex_2022_wired`, `flashfs-read-payload`). Where the answer comes from
    /// is not established, so both transports are tried and whatever arrives is reported.
    fn probe_onboard_profile(&self, slot: u8) -> Result<Vec<(String, Vec<u8>)>> {
        use crate::devices::keyboards::apex_pro::tkl_2023::profile::{PROFILE_CHUNK_SIZE, PROFILE_CHUNKS};
        let family = self.binding_family()?;
        if family.protocol() != MappingProtocol::Generation2022 {
            return Err(Error::DeviceCommunication(
                "the on-board profile of this keyboard is read with another protocol".to_string(),
            ));
        }
        let report_len = family.feature_report_size();
        // GG's configuration files of this family start at 0x80.
        let file_id = 0x80 + slot;
        let mut answers = Vec::new();

        // The frame GG sends every few seconds next to the profile frames: in its own specification it is
        // a `read-chunk` (`base_apex_2022_wired`, the profile write flow), so it may be the read of the
        // file. What it answers is not known.
        let mut open = vec![0u8; crate::devices::KEYBOARD_REPORT_SIZE];
        open[1] = 0x02;
        open[2] = 0x01;
        open[3] = file_id;
        self.write_profile_packet(&open)?;
        match self.read_profile_input_packet(crate::devices::KEYBOARD_REPORT_SIZE, 300) {
            Ok(Some(answer)) => answers.push((format!("02 01 {file_id:02X}, interrupt endpoint"), answer)),
            Ok(None) => tracing::debug!("the interrupt endpoint answered nothing for 02 01"),
            Err(error) => tracing::debug!("the interrupt endpoint did not answer 02 01: {error}"),
        }

        for chunk in 0..PROFILE_CHUNKS {
            let offset = chunk * PROFILE_CHUNK_SIZE;
            let mut request = vec![0u8; report_len];
            request[1] = 0x83;
            request[2] = 0x01;
            request[3] = file_id;
            request[4..6].copy_from_slice(&(PROFILE_CHUNK_SIZE as u16).to_le_bytes());
            request[6..10].copy_from_slice(&(offset as u32).to_le_bytes());
            self.send_feature(&request, report_len)?;
            match self.read_profile_feature_packet(0, report_len) {
                Ok(answer) => answers.push((format!("83 01 {file_id:02X}, feature report, chunk {chunk}"), answer)),
                Err(error) => tracing::debug!("the feature report did not answer chunk {chunk}: {error}"),
            }
            match self.read_profile_input_packet(report_len, 200) {
                Ok(Some(answer)) => {
                    answers.push((
                        format!("83 01 {file_id:02X}, interrupt endpoint, chunk {chunk}"),
                        answer,
                    ));
                }
                Ok(None) => tracing::debug!("the interrupt endpoint answered nothing for chunk {chunk}"),
                Err(error) => tracing::debug!("the interrupt endpoint did not answer chunk {chunk}: {error}"),
            }
        }
        Ok(answers)
    }

    /// Push the on-board profile of the 2022+ family, the way GG does.
    async fn push_profile(&self, slot: u8, blob: &[u8]) -> Result<()> {
        use crate::devices::keyboards::apex_pro::tkl_2023::profile::{PROFILE_CHUNK_SIZE, PROFILE_CHUNKS};
        let family = self.binding_family()?;
        if family.protocol() != MappingProtocol::Generation2022 {
            return Err(Error::DeviceCommunication(
                "the on-board profile of this keyboard is written with another protocol".to_string(),
            ));
        }
        if blob.len() != PROFILE_CHUNK_SIZE * PROFILE_CHUNKS {
            return Err(Error::DeviceCommunication(format!(
                "the profile holds {} bytes, the format wants {}",
                blob.len(),
                PROFILE_CHUNK_SIZE * PROFILE_CHUNKS
            )));
        }
        let file_id = 0x80 + slot;

        // The slot is erased before the chunks go in.
        self.send_command_async(ProfileEraseCommand { file: file_id }).await?;

        self.write_profile_chunks(file_id, blob).await?;

        // The profile is validated, then the slot is deployed.
        self.send_command_async(ProfileSlotCommand {
            command: CommandCode::ProfileValidate,
            slot,
        })
        .await?;
        self.send_command_async(ProfileSlotCommand {
            command: CommandCode::ProfileDeploy,
            slot,
        })
        .await
    }

    /// The raw answers of a live mapping read, as the keyboard sent them.
    ///
    /// The request goes out frame by frame, the way the family sends it, and every transport that
    /// answered is reported with its bytes.
    fn probe_live_mappings(&self, layer: MappingLayer) -> Result<Vec<(String, Vec<u8>)>> {
        let family = self.binding_family()?;
        let protocol = family.protocol();
        let report_len = family.feature_report_size();
        let placeholders: Vec<MappingEntry> = family.live_hids().into_iter().map(MappingEntry::unbound).collect();
        let mut answers: Vec<(String, Vec<u8>)> = Vec::new();

        for frame in mappings::frames(protocol, report_len, &placeholders) {
            let hids: Vec<u8> = frame.iter().map(|entry| entry.hid_code).collect();
            let command = MappingReadCommand {
                protocol,
                report_len,
                layer,
                hids: &hids,
            };
            let mut buffer = vec![0u8; report_len];
            let size = self.report_builder.build_report(command, &mut buffer)?;
            self.send_feature(&buffer, size)?;

            match self.read_profile_feature_packet(0, report_len) {
                Ok(answer) => answers.push(("feature report".to_string(), answer)),
                Err(error) => tracing::debug!("the feature report did not answer: {error}"),
            }
            match self.read_profile_input_packet(report_len, 200) {
                Ok(Some(answer)) => answers.push(("interrupt endpoint".to_string(), answer)),
                Ok(None) => tracing::debug!("the interrupt endpoint answered nothing"),
                Err(error) => tracing::debug!("the interrupt endpoint did not answer: {error}"),
            }
        }
        Ok(answers)
    }

    // === Per-Key RGB Control Implementation ===

    fn supports_per_key_rgb(&self) -> bool {
        self.key_mapping.is_some()
    }

    fn get_key_mapping(&self) -> Option<&KeyMapping> {
        self.key_mapping.as_ref()
    }

    async fn set_key_color(&mut self, key_id: KeyId, color: Color) -> Result<()> {
        let mapping = self.key_mapping.as_ref().ok_or_else(|| {
            Error::DeviceCommunication("Per-key RGB not supported - no key mapping available".to_string())
        })?;

        let address = mapping
            .get_key_address(key_id)
            .ok_or_else(|| Error::DeviceCommunication(format!("Key {:?} not found in key mapping", key_id)))?;

        self.set_key_color_direct(address, color).await
    }

    async fn set_key_colors(&mut self, key_colors: &[(KeyId, Color)]) -> Result<()> {
        let mapping = self.key_mapping.as_ref().ok_or_else(|| {
            Error::DeviceCommunication("Per-key RGB not supported - no key mapping available".to_string())
        })?;

        let mut builder = PerKeyRgbBuilder::new(super::hid_reports::PerKeyAddressingMode::HidCode);
        for (key_id, color) in key_colors {
            if let Some(address) = mapping.get_key_address(*key_id) {
                builder.add_key_matrix(address, *color);
            } else {
                tracing::warn!("Key {:?} not found in key mapping", key_id);
            }
        }

        if builder.is_empty() {
            return Err(Error::DeviceCommunication(
                "No valid keys found in key mapping".to_string(),
            ));
        }

        let command = builder.build();
        for fragment in command.fragment_into_reports() {
            self.send_command_async(fragment).await?;
        }
        Ok(())
    }

    async fn set_key_color_direct(&mut self, address: KeyAddress, color: Color) -> Result<()> {
        self.send_command_async(PerKeyRgbCommand::single_key(address, color))
            .await
    }

    async fn set_key_colors_direct(&mut self, key_colors: &[(KeyAddress, Color)]) -> Result<()> {
        if key_colors.is_empty() {
            return Err(Error::DeviceCommunication("No key colors provided".to_string()));
        }

        let mut builder = PerKeyRgbBuilder::new(super::hid_reports::PerKeyAddressingMode::HidCode);

        for (address, color) in key_colors {
            builder.add_key_matrix(*address, *color);
        }

        self.send_command_async(builder.build()).await
    }

    async fn clear_per_key_rgb(&mut self) -> Result<()> {
        if let Some(ref mapping) = self.key_mapping {
            let black_keys: Vec<(KeyId, Color)> = mapping
                .get_all_keys()
                .iter()
                .map(|&key_id| (key_id, Color::BLACK))
                .collect();

            if !black_keys.is_empty() {
                self.set_key_colors(&black_keys).await
            } else {
                Ok(())
            }
        } else {
            let mut builder = PerKeyRgbBuilder::new(super::hid_reports::PerKeyAddressingMode::HidCode);

            for hid_code in 0..120 {
                builder.add_key_matrix(KeyAddress::new(hid_code), Color::BLACK);
            }

            let command = builder.build();
            let mut buffer = [0u8; 65];
            let size = self.report_builder.build_report(command, &mut buffer)?;
            self.send_report_async(&buffer[..size]).await
        }
    }

    async fn set_key_region(&mut self, start_hid: u8, count: u8, color: Color) -> Result<()> {
        let mut builder = PerKeyRgbBuilder::new(super::hid_reports::PerKeyAddressingMode::HidCode);
        builder.set_region(start_hid, count, color);

        if builder.is_empty() {
            return Err(Error::DeviceCommunication(
                "Invalid region - no keys to set".to_string(),
            ));
        }

        self.send_command_async(builder.build()).await
    }

    // === Zone-based RGB Fallback Implementation ===

    fn get_zone_mapping(&self) -> Option<&ZoneMap> {
        self.zone_mapping.as_ref()
    }

    async fn set_zone_effect(&mut self, effect: ZoneEffect) -> Result<()> {
        self.zone_fallback.set_current_effect(effect.clone());
        let colors = effect.compute_colors(self.zone_count, 0.0);
        self.set_zone_colors_with_retry(&colors, 3).await
    }

    async fn simulate_per_key_with_zones(&mut self, key_colors: &[(KeyId, Color)]) -> Result<()> {
        if let Some(zone_colors) = self
            .zone_fallback
            .simulate_per_key_effect(self.info.product_id, key_colors)
        {
            self.set_zone_colors_with_retry(&zone_colors, 3).await
        } else if !key_colors.is_empty() {
            let avg_color = self.compute_average_color(key_colors);
            self.set_color(avg_color).await?;
            self.apply().await
        } else {
            self.set_color(Color::BLACK).await?;
            self.apply().await
        }
    }

    async fn set_zone_colors_with_retry(&mut self, colors: &[Color], max_retries: usize) -> Result<()> {
        let mut last_error = None;

        for attempt in 0..max_retries {
            match self.set_zone_colors(colors).await {
                Ok(()) => {
                    if attempt > 0 {
                        tracing::info!("Zone RGB succeeded on attempt {}", attempt + 1);
                    }
                    return Ok(());
                }
                Err(e) => {
                    last_error = Some(e);
                    if attempt < max_retries - 1 {
                        tracing::warn!("Zone RGB attempt {} failed, retrying: {:?}", attempt + 1, last_error);
                        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                    }
                }
            }
        }

        if let Some(e) = last_error {
            tracing::error!("Zone RGB failed after {} attempts", max_retries);
            Err(e)
        } else {
            Err(Error::DeviceCommunication(
                "Zone RGB failed with unknown error".to_string(),
            ))
        }
    }

    async fn test_zone_reliability(&mut self) -> Result<Vec<bool>> {
        let mut results = Vec::new();

        for zone_index in 0..self.zone_count {
            let mut zone_colors = vec![Color::BLACK; self.zone_count];
            zone_colors[zone_index] = Color::WHITE;

            let success = self.set_zone_colors(&zone_colors).await.is_ok();
            results.push(success);

            if !success {
                tracing::warn!("Zone {} failed reliability test", zone_index);
            }

            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }

        let _ = self.set_color(Color::BLACK).await;

        tracing::info!(
            "Zone reliability test completed: {}/{} zones working",
            results.iter().filter(|&&x| x).count(),
            results.len()
        );

        Ok(results)
    }

    // === Per-Key RGB Effect Implementation ===

    fn supports_per_key_effects(&self) -> bool {
        self.per_key_controller.is_some()
    }

    async fn set_per_key_effect(&mut self, effect: PerKeyEffect) -> Result<()> {
        let key_colors = if let Some(ref mut controller) = self.per_key_controller {
            controller.set_effect(effect.clone());
            Some(controller.compute_key_colors().to_vec())
        } else {
            None
        };

        if let Some(colors) = key_colors {
            self.set_key_colors(&colors).await?;
            self.apply().await
        } else {
            self.convert_per_key_to_zones(&effect).await
        }
    }

    fn get_per_key_effect(&self) -> Option<&PerKeyEffect> {
        self.per_key_controller.as_ref().map(|c| c.effect())
    }

    async fn trigger_key_reactive(&mut self, keys: &[KeyId], duration: f32) -> Result<()> {
        let key_colors = if let Some(ref mut controller) = self.per_key_controller {
            controller.trigger_reactive(keys, duration);
            Some(controller.compute_key_colors().to_vec())
        } else {
            None
        };

        if let Some(colors) = key_colors {
            self.set_key_colors(&colors).await?;
            self.apply().await
        } else if !keys.is_empty() {
            self.simulate_per_key_with_zones(&keys.iter().map(|&k| (k, Color::WHITE)).collect::<Vec<_>>())
                .await
        } else {
            Ok(())
        }
    }

    async fn apply_per_key_effect_with_brightness(&mut self, brightness: f32) -> Result<()> {
        let key_colors = if let Some(ref mut controller) = self.per_key_controller {
            controller.set_brightness(brightness.clamp(0.0, 1.0));
            Some(controller.compute_key_colors().to_vec())
        } else {
            None
        };

        if let Some(colors) = key_colors {
            self.set_key_colors(&colors).await?;
            self.apply().await
        } else {
            self.set_brightness((brightness * 100.0) as u8).await?;
            self.apply().await
        }
    }

    async fn convert_per_key_to_zones(&mut self, effect: &PerKeyEffect) -> Result<()> {
        let zone_effect = match effect {
            PerKeyEffect::Static { color } => ZoneEffect::Solid(*color),

            PerKeyEffect::Breathing { color, speed: _ } => ZoneEffect::Breathing {
                colors: vec![*color],
                phase_offset: 0.0,
            },

            PerKeyEffect::Spectrum { speed: _ } => ZoneEffect::Wave {
                colors: Color::RAINBOW_COLORS.to_vec(),
                offset: 0.0,
            },

            PerKeyEffect::Wave {
                colors,
                speed: _,
                direction: _,
            } => {
                if colors.is_empty() {
                    ZoneEffect::Solid(Color::BLACK)
                } else {
                    ZoneEffect::Wave {
                        colors: colors.clone(),
                        offset: 0.0,
                    }
                }
            }

            PerKeyEffect::Gradient {
                start,
                end,
                direction: _,
            } => ZoneEffect::Gradient {
                start: *start,
                end: *end,
            },

            PerKeyEffect::GameZone {
                wasd_color,
                default_color,
                ..
            } => ZoneEffect::Alternating(vec![*wasd_color, *default_color]),

            PerKeyEffect::Custom { key_colors } => {
                if key_colors.is_empty() {
                    ZoneEffect::Solid(Color::BLACK)
                } else {
                    let (total_r, total_g, total_b) =
                        key_colors.values().fold((0u32, 0u32, 0u32), |(r, g, b), color| {
                            (r + color.r as u32, g + color.g as u32, b + color.b as u32)
                        });
                    let count = key_colors.len() as u32;

                    let avg_color = Color::new(
                        (total_r / count) as u8,
                        (total_g / count) as u8,
                        (total_b / count) as u8,
                    );
                    ZoneEffect::Solid(avg_color)
                }
            }

            PerKeyEffect::Off => ZoneEffect::Solid(Color::BLACK),

            _ => ZoneEffect::Solid(Color::WHITE),
        };

        self.set_zone_effect(zone_effect).await
    }

    // === Performance Optimization Implementation ===

    fn get_rgb_performance_stats(&self) -> Option<&crate::performance::PerformanceStats> {
        self.per_key_controller.as_ref().and_then(|c| c.get_performance_stats())
    }

    fn get_optimal_frame_time(&self) -> Option<std::time::Duration> {
        self.per_key_controller.as_ref().and_then(|c| c.get_frame_time())
    }

    fn cleanup_rgb_caches(&mut self) {
        if let Some(ref mut controller) = self.per_key_controller {
            controller.cleanup_performance_caches();
        }
    }

    fn set_performance_optimization(&mut self, enabled: bool) {
        if let Some(ref mut controller) = self.per_key_controller {
            if enabled {
                controller.enable_performance_optimization();
            } else {
                controller.disable_performance_optimization();
            }
        }
    }

    fn read_actuation_point(&mut self) -> Result<u8> {
        if let Some(value) = self.actuation_point_cache {
            Ok(value)
        } else {
            Err(Error::DeviceCommunication(
                "Reading actuation point not yet implemented - HID read command not discovered and no cached value available. Hint: the actuation point can currently only be retrieved if it was set earlier in this session; cache the value you set instead of relying on reading it back.".to_string(),
            ))
        }
    }
}

/// Macro to delegate common `Keyboard` trait methods to `self.inner`.
/// This avoids duplicating dozens of identical trait method implementations.
///
/// `apply` is deliberately not generated here: devices that stream colours in
/// direct mode must suppress it, so each implementation states its own policy.
#[macro_export]
macro_rules! impl_keyboard_with_delegation {
    ($type:ty, { $($custom:item)* }) => {
        #[async_trait]
        impl Keyboard for $type {
            $($custom)*
            fn zone_count(&self) -> usize { self.inner.zone_count() }
            fn supports_per_key_rgb(&self) -> bool { self.inner.supports_per_key_rgb() }
            fn get_key_mapping(&self) -> Option<&KeyMapping> { self.inner.get_key_mapping() }
            async fn clear_per_key_rgb(&mut self) -> Result<()> { self.set_color(Color::BLACK).await }
            async fn write_live_mappings(&self, bindings: &$crate::devices::keyboards::mappings::LiveBindings) -> Result<()> { self.inner.write_live_mappings(bindings).await }
            fn read_live_mappings(&self, layer: $crate::devices::hid_reports::MappingLayer) -> Result<Vec<$crate::devices::hid_reports::MappingEntry>> { self.inner.read_live_mappings(layer) }
            fn probe_live_mappings(&self, layer: $crate::devices::hid_reports::MappingLayer) -> Result<Vec<(String, Vec<u8>)>> { self.inner.probe_live_mappings(layer) }
            fn probe_onboard_profile(&self, slot: u8) -> Result<Vec<(String, Vec<u8>)>> { self.inner.probe_onboard_profile(slot) }
            async fn push_profile(&self, slot: u8, blob: &[u8]) -> Result<()> { self.inner.push_profile(slot, blob).await }
            fn get_zone_mapping(&self) -> Option<&ZoneMapping> { self.inner.get_zone_mapping() }
            async fn set_zone_effect(&mut self, effect: ZoneEffect) -> Result<()> { self.inner.set_zone_effect(effect).await }
            async fn simulate_per_key_with_zones(&mut self, key_colors: &[(KeyId, Color)]) -> Result<()> { self.inner.simulate_per_key_with_zones(key_colors).await }
            async fn set_zone_colors_with_retry(&mut self, colors: &[Color], max_retries: usize) -> Result<()> { self.inner.set_zone_colors_with_retry(colors, max_retries).await }
            async fn test_zone_reliability(&mut self) -> Result<Vec<bool>> { self.inner.test_zone_reliability().await }
            fn supports_per_key_effects(&self) -> bool { self.inner.supports_per_key_effects() }
            async fn set_per_key_effect(&mut self, effect: PerKeyEffect) -> Result<()> { self.inner.set_per_key_effect(effect).await }
            fn get_per_key_effect(&self) -> Option<&PerKeyEffect> { self.inner.get_per_key_effect() }
            async fn trigger_key_reactive(&mut self, keys: &[KeyId], duration: f32) -> Result<()> { self.inner.trigger_key_reactive(keys, duration).await }
            async fn apply_per_key_effect_with_brightness(&mut self, brightness: f32) -> Result<()> { self.inner.apply_per_key_effect_with_brightness(brightness).await }
            async fn convert_per_key_to_zones(&mut self, effect: &PerKeyEffect) -> Result<()> { self.inner.convert_per_key_to_zones(effect).await }
            fn get_rgb_performance_stats(&self) -> Option<&$crate::performance::PerformanceStats> { self.inner.get_rgb_performance_stats() }
            fn get_optimal_frame_time(&self) -> Option<std::time::Duration> { self.inner.get_optimal_frame_time() }
            fn cleanup_rgb_caches(&mut self) { self.inner.cleanup_rgb_caches() }
            fn set_performance_optimization(&mut self, enabled: bool) { self.inner.set_performance_optimization(enabled) }
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::product_ids;
    use crate::devices::{HidCommand, PerKeyAddressingMode};

    #[test]
    fn live_keybind_gate_refuses_apex_pro_2024_without_affecting_other_models() {
        let error = GenericKeyboard::ensure_live_mapping_write_allowed(product_ids::APEX_PRO_2024)
            .expect_err("unqualified model must be blocked");
        assert!(error.to_string().contains("live keybind writes are disabled"));
        assert!(GenericKeyboard::ensure_live_mapping_write_allowed(product_ids::APEX_7).is_ok());
    }

    fn create_test_device_info() -> DeviceInfo {
        DeviceInfo {
            name: std::borrow::Cow::Borrowed("Test Apex Pro TKL 2023"),
            device_type: crate::devices::DeviceType::Keyboard,
            vendor_id: crate::STEELSERIES_VENDOR_ID,
            product_id: product_ids::APEX_PRO_TKL_2023,
            interface_number: 1,
            usage_page: 0xFFC0,
            usage: 0x01,
            serial_number: Some("TEST123".to_string()),
            manufacturer: Some("SteelSeries".to_string()),
            path: "/test/device/path".to_string(),
        }
    }

    #[test]
    fn test_per_key_rgb_support_detection() {
        let _info = create_test_device_info();

        let db = KeyMappingDatabase::new();

        assert!(db.supports_product(product_ids::APEX_PRO_TKL_2023));
        assert!(db.get_mapping(product_ids::APEX_PRO_TKL_2023).is_some());

        assert!(!db.supports_product(0xFFFF));
        assert!(db.get_mapping(0xFFFF).is_none());
    }

    #[test]
    fn test_key_mapping_integration() {
        let db = KeyMappingDatabase::new();

        if let Some(mapping) = db.get_mapping(product_ids::APEX_PRO_TKL_2023) {
            assert!(mapping.supports_key(KeyId::A));
            assert!(mapping.supports_key(KeyId::Enter));
            assert!(mapping.supports_key(KeyId::Space));
            assert!(mapping.supports_key(KeyId::Escape));

            assert!(mapping.get_key_address(KeyId::A).is_some());
            assert!(mapping.get_key_address(KeyId::Enter).is_some());

            let stats = mapping.get_stats();
            assert!(stats.total_keys > 0);
            assert!(stats.utilization > 0.0);
        }
    }

    #[test]
    fn test_per_key_rgb_builder_integration() {
        let db = KeyMappingDatabase::new();

        if let Some(mapping) = db.get_mapping(product_ids::APEX_PRO_TKL_2023) {
            let mut builder = PerKeyRgbBuilder::with_key_mapping(mapping.clone());

            let result = builder.add_key_logical(KeyId::A, Color::RED);
            assert!(result.is_ok());

            let result = builder.add_key_logical(KeyId::S, Color::GREEN);
            assert!(result.is_ok());

            let result = builder.add_key_logical(KeyId::D, Color::BLUE);
            assert!(result.is_ok());

            assert_eq!(builder.key_count(), 3);

            let command = builder.build();
            assert_eq!(command.key_count(), 3);
            assert_eq!(command.addressing_mode, PerKeyAddressingMode::HidCode);

            assert!(command.validate().is_ok());
        }
    }

    #[test]
    fn test_zone_count_mapping() {
        assert_eq!(zone_count_for_product_id(product_ids::APEX_PRO_TKL_2023), 9);
        assert_eq!(zone_count_for_product_id(product_ids::APEX_3), 10);
        assert_eq!(zone_count_for_product_id(product_ids::APEX_3_TKL), 8);

        assert_eq!(zone_count_for_product_id(0xFFFF), 1);
    }

    #[test]
    #[allow(deprecated)]
    fn test_per_key_addressing_modes() {
        assert_ne!(PerKeyAddressingMode::Matrix, PerKeyAddressingMode::Logical);

        let matrix_builder = PerKeyRgbBuilder::new(PerKeyAddressingMode::Matrix);
        assert!(matrix_builder.is_empty());

        let db = KeyMappingDatabase::new();
        if let Some(mapping) = db.get_mapping(product_ids::APEX_PRO_TKL_2023) {
            let logical_builder = PerKeyRgbBuilder::with_key_mapping(mapping.clone());
            assert!(logical_builder.is_empty());
        }
    }

    #[test]
    fn test_key_address_bounds() {
        // KeyAddress now uses HID codes instead of row/col
        let addr = KeyAddress::new(30); // HID code 30 (1 key)
        assert_eq!(addr.hid_code, 30);

        let mut command = PerKeyRgbCommand::new(PerKeyAddressingMode::HidCode);

        command.set_key_color(KeyAddress::new(30), Color::RED);
        assert!(command.validate().is_ok());

        // HID code 0 is invalid (not a standard USB HID keycode)
        command.set_key_color(KeyAddress::new(0), Color::BLUE);
        assert!(command.validate().is_err());
    }

    #[test]
    fn test_supported_product_ids() {
        let db = KeyMappingDatabase::new();
        let supported_products = db.get_supported_products();

        assert!(supported_products.contains(&product_ids::APEX_PRO_TKL_2023));
        assert!(supported_products.contains(&product_ids::APEX_PRO));
        assert!(supported_products.contains(&product_ids::APEX_PRO_TKL));

        assert!(!supported_products.is_empty());
    }
}
