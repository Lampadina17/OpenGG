//! The Apex 7 keyboard device: GG's legacy-family direct lighting (`00 3A`, through
//! [`ApexProTkl2023`], `[EXPERIMENTAL]` here), plus the on-board profile read, write and deploy of its legacy
//! "macho" protocol.
//!
//! Frame construction, reply parsing, payload geometry and decoding live in
//! [`crate::devices::keyboards::protocol::macho::profile`]; every wire fact the transfers depend on is stated
//! there. This module is the transfer machinery: the firmware poll, the pull frames, the pacing read that
//! follows each pull, the payload reads, and the assembly of a
//! [`ProfileImage`](crate::devices::keyboards::protocol::macho::profile::ProfileImage).
//!
//! Transfers run on the handle this device already owns - the collection the device manager opened, held
//! open for the whole transfer. `usbhid` polls a collection's interrupt endpoint only while a descriptor on
//! that node is open, so the interrupt reports the transfers consume (the `0x90` answer, the packet after
//! each pull) only arrive on a handle that stays open.
//!
//! Read, write and deploy of a profile slot are confirmed on hardware on an Apex 7 (`0x1612`) under Linux
//! (2026-10-20). Decode and encode are verified against clean and modified profiles; the field meanings
//! inside the OLED and macro blocks stay reverse-engineered.

use std::ops::{Deref, DerefMut};

use async_trait::async_trait;

use crate::devices::key_mapping::{KeyId, KeyMapping};
use crate::devices::keyboards::apex_pro::tkl_2023::ApexProTkl2023;
use crate::devices::keyboards::onboard::OnboardProfileCodec;
use crate::devices::keyboards::protocol::macho::profile::{
    Apex7Onboard, OLED_LEN, OLED_OFFSET, ProfileImage, WriteStats, checksum_offset, compute_checksum,
    payload_len_for_schema, schema_of, validate_profile,
};
use crate::devices::keyboards::{GenericKeyboard, Keyboard};
use crate::devices::zone_mapping::{ZoneEffect, ZoneMapping};
use crate::devices::{Device, DeviceType};
use crate::error::{Error, Result};
use crate::rgb::{Color, PerKeyEffect};

// Transfers use the packet I/O of the keyboard this device owns: `write_profile_packet` for output frames
// (not `send_report`, whose padded write drops a report byte-identical to one sent in the last 50 ms - see
// [`Apex7::write_output_command`]), `send_feature` for the feature-report read request, and
// `read_profile_feature_packet` / `read_profile_input_packet` for the two reply shapes.
//
// Confirmed on hardware on an Apex 7 (`0x1612`): the firmware poll, the pull, the pacing read, the payload
// read-back, the write-side frames and the deploy all complete. A profile slot is collected without GG's
// opening chain and closing sequence, so this crate sends neither.

/// Apex 7 keyboard device, with the on-board profile read on its own handle.
///
/// Discovery builds this class for product ID `0x1612` and for nothing else (`discovery::open_keyboard`),
/// so the on-board scope is the class itself: [`Keyboard::onboard_codec`] answers it, and
/// [`Keyboard::supports_onboard_profile`](crate::devices::keyboards::Keyboard::supports_onboard_profile)
/// reports that answer for the keyboard the manager opened. No product-ID table is consulted.
pub struct Apex7 {
    /// The direct lighting class, which derefs to the generic keyboard the on-board transfers run on. Its own
    /// overrides are lighting and screen methods only; everything else reaches the generic keyboard unchanged.
    inner: ApexProTkl2023,
}

impl Apex7 {
    pub fn new(keyboard: GenericKeyboard) -> Self {
        Self {
            inner: ApexProTkl2023::new(keyboard),
        }
    }

    fn generic(&self) -> &GenericKeyboard {
        &self.inner
    }

    fn generic_mut(&mut self) -> &mut GenericKeyboard {
        &mut self.inner
    }
    pub fn write_screen_bitmap(&self, bitmap: &crate::screen::ScreenBitmap, profile: u8) -> Result<()> {
        validate_profile(profile)?;

        let image = self.read_profile(profile)?;
        let payload_len = payload_len_for_schema(schema_of(&image.data))?;
        if image.data.len() < payload_len {
            return Err(Error::Profile(format!(
                "slot {profile} holds {} bytes, the payload needs {payload_len}",
                image.data.len()
            )));
        }

        let mut payload = image.data[..payload_len].to_vec();
        let picture = bitmap.to_layout(self.screen_layout());
        payload[OLED_OFFSET..OLED_OFFSET + OLED_LEN].copy_from_slice(&picture);

        // The payload carries a checksum word, so the picture changes it.
        let crc_offset = checksum_offset(payload_len);
        let crc = compute_checksum(&payload[..crc_offset]);
        payload[crc_offset..crc_offset + 4].copy_from_slice(&crc.to_le_bytes());

        self.write_profile(profile, &payload)?;
        self.deploy_profile(profile)?;

        tracing::info!("screen written into slot {profile} and deployed");
        Ok(())
    }

    pub fn read_profile(&self, profile: u8) -> Result<ProfileImage> {
        self.generic().read_profile(profile)
    }

    /// Write one on-board profile slot with `payload` bytes, then deploy the slot.
    pub fn write_profile(&self, profile: u8, payload: &[u8]) -> Result<WriteStats> {
        self.generic().write_profile(profile, payload)
    }

    /// Make the keyboard run a profile slot.
    pub fn deploy_profile(&self, profile: u8) -> Result<()> {
        self.generic().deploy_profile(profile)
    }
}

// Delegate Device trait.
impl Deref for Apex7 {
    type Target = GenericKeyboard;

    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl DerefMut for Apex7 {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.inner
    }
}

// Delegate Device trait.
impl Device for Apex7 {
    fn info(&self) -> &crate::devices::DeviceInfo {
        self.generic().info()
    }

    fn device_type(&self) -> DeviceType {
        self.generic().device_type()
    }

    fn initialize(&mut self) -> Result<()> {
        self.generic_mut().initialize()
    }

    fn close(&mut self) -> Result<()> {
        self.generic_mut().close()
    }

    fn is_connected(&self) -> bool {
        self.generic().is_connected()
    }

    fn send_raw(&mut self, data: &[u8]) -> Result<()> {
        self.generic_mut().send_raw(data)
    }

    fn receive_raw(&mut self, buf: &mut [u8]) -> Result<usize> {
        self.generic_mut().receive_raw(buf)
    }
}

// Delegate Keyboard trait; the on-board profile methods are this device's own.
crate::impl_keyboard_with_delegation!(Apex7, {
    /// This class answers the Apex 7 codec, and discovery builds it only for the Apex 7 collection
    /// (`usage_page 0xFFC0, usage 0x9F`, product ID `0x1612`). That is the whole on-board scope: the
    /// `0x1614` / `0x1616` / `0x1618` boards GG lists on this platform are built as their own classes and
    /// answer no codec, so a file's recorded product ID is checked by the class that reads it, not by a
    /// product-ID table the codec keeps.
    fn onboard_codec(&self) -> Option<&'static dyn OnboardProfileCodec> {
        Some(&Apex7Onboard)
    }

    fn begin_onboard_transaction(&self) -> Result<crate::devices::keyboards::io_gate::DeviceIoGuard<'_>> {
        self.generic().begin_onboard_transaction()
    }

    async fn read_onboard_profile(&self, profile: u8) -> Result<ProfileImage> {
        self.read_profile(profile)
    }

    async fn read_onboard_profile_region(&self, profile: u8, pulls: usize) -> Result<ProfileImage> {
        self.read_profile_region(profile, pulls)
    }

    async fn write_onboard_profile(&self, profile: u8, payload: &[u8]) -> Result<WriteStats> {
        self.write_profile(profile, payload)
    }

    async fn load_onboard_profile(&self, profile: u8) -> Result<()> {
        self.deploy_profile(profile)
    }

    /// The Apex 7 carries an OLED, and its picture lives in the profile.
    fn has_screen(&self) -> bool {
        true
    }

    async fn write_screen(&mut self, bitmap: &crate::screen::ScreenBitmap, slot: u8) -> Result<()> {
        self.write_screen_bitmap(bitmap, slot)
    }

    /// `[EXPERIMENTAL]` GG's `gamesense_oled_display` (`00 61`), as on the Apex Pro 2024; the picture is not
    /// written into a profile.
    async fn write_screen_gamesense(&mut self, bitmap: &crate::screen::ScreenBitmap) -> Result<()> {
        self.inner.write_screen_gamesense(bitmap).await
    }

    /// `[EXPERIMENTAL]` GG's `disable_gamesense_oled` (`69`).
    async fn release_screen(&mut self) -> Result<()> {
        self.inner.release_screen().await
    }

    // Lighting is GG's legacy-family direct frame `00 3A` (spec `apex_7` on `base_apex_legacy`), sent by the
    // direct class; `[EXPERIMENTAL]` on this board. Before 2026-12-09 it was the generic `21 FF` frame. The
    // actuation methods go to the direct class too, which refuses them here (no capability row).
    async fn apply(&mut self) -> Result<()> {
        self.inner.apply().await
    }

    async fn set_color(&mut self, color: Color) -> Result<()> {
        self.inner.set_color(color).await
    }

    async fn set_zone_colors(&mut self, colors: &[Color]) -> Result<()> {
        self.inner.set_zone_colors(colors).await
    }

    async fn set_brightness(&mut self, brightness: u8) -> Result<()> {
        self.inner.set_brightness(brightness).await
    }

    async fn set_key_color(&mut self, key_id: KeyId, color: Color) -> Result<()> {
        self.inner.set_key_color(key_id, color).await
    }

    async fn set_key_colors(&mut self, key_colors: &[(KeyId, Color)]) -> Result<()> {
        self.inner.set_key_colors(key_colors).await
    }

    async fn set_key_color_direct(&mut self, address: crate::devices::KeyAddress, color: Color) -> Result<()> {
        self.inner.set_key_color_direct(address, color).await
    }

    async fn set_key_colors_direct(&mut self, key_colors: &[(crate::devices::KeyAddress, Color)]) -> Result<()> {
        self.inner.set_key_colors_direct(key_colors).await
    }

    async fn set_key_region(&mut self, start_hid: u8, count: u8, color: Color) -> Result<()> {
        self.inner.set_key_region(start_hid, count, color).await
    }

    fn read_actuation_point(&mut self) -> Result<u8> {
        self.inner.read_actuation_point()
    }

    fn set_actuation_point(&mut self, value: u8) -> Result<()> {
        self.inner.set_actuation_point(value)
    }

    fn set_actuation_point_mm(&mut self, mm: f32) -> Result<()> {
        self.inner.set_actuation_point_mm(mm)
    }
});
