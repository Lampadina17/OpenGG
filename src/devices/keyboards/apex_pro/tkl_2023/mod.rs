//! Apex Pro TKL 2023 specific implementations.

pub mod caps;
pub mod profile;

use crate::Result;
use crate::devices::hid_reports::{
    ActuationCommand, AnalogKeyCommand, Apex2022DisplayCommand, CommandCode, DirectFrameCommand, DirectInitCommand,
    GameSenseOledDisplayCommand, HallLayer, HidCommand, HidDeviceType, HidReportBuilder, KEYBOARD_REPORT_SIZE,
    PROFILE_CHUNK_REPORT_SIZE, RapidTapPair, ScreenBitmapCommand, ScreenCommitCommand,
};
use crate::devices::hid_reports::{DeviceQueryCommand, MacroReadCommand, MetaToggleCommand, RegionWriteCommand};
use crate::devices::key_mapping::{KeyAddress, KeyId, KeyMapping};
use crate::devices::keyboards::models::{DirectFrame, keyboard_model};
use crate::devices::keyboards::{GenericKeyboard, Keyboard};
use crate::devices::product_ids;
use crate::devices::zone_mapping::{ZoneEffect, ZoneMapping};
use crate::devices::{Device, DeviceInfo, DeviceType};
use crate::rgb::{Color, PerKeyEffect};
use async_trait::async_trait;
use std::ops::{Deref, DerefMut};

/// Apex 2023 new protocol report length (from OpenRGB reverse engineering). The packet ids live in
/// [`CommandCode`]; the original Apex Pro (PID 0x1610) uses OpenRGB's Gen 1 id `0x3A` with the same
/// 643-byte layout and key table, no init. Untested here (issue #283).
const APEX_2023_PACKET_LENGTH: usize = DirectInitCommand::REPORT_SIZE;

/// [EXPERIMENTAL] Report length of the Apex 9 TKL / Apex 9 Mini direct frame (OpenRGB's
/// `direct_packet_length_map`, via a community fork). Holds `(513 - 3) / 4 = 127` entries.
const APEX_9_PACKET_LENGTH: usize = 513;

/// TKL key HID codes (from OpenRGB SteelSeriesApexController.cpp).
const TKL_KEYS: &[u8] = &[
    0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B, 0x0C, 0x0D, 0x0E, 0x0F, 0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16,
    0x17, 0x18, 0x19, 0x1A, 0x1B, 0x1C, 0x1D, 0x1E, 0x1F, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x28, 0x29,
    0x2A, 0x2B, 0x2C, 0x2D, 0x2E, 0x2F, 0x30, 0x32, 0x33, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3A, 0x3B, 0x3C, 0x3D,
    0x3E, 0x3F, 0x40, 0x41, 0x42, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4A, 0x4B, 0x4C, 0x4D, 0x4E, 0x4F, 0x50,
    0x51, 0x52, 0x64, 0xE0, 0xE1, 0xE2, 0xE3, 0xE4, 0xE5, 0xE6, 0xE7, 0xF0, 0x31, 0x87, 0x88, 0x89, 0x8A, 0x8B, 0x53,
    0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5A, 0x5B, 0x5C, 0x5D, 0x5E, 0x5F, 0x60, 0x61, 0x62, 0x63,
    // The SteelSeries logo LED. Omitting it leaves the logo lit in the previous
    // profile colour while the rest of the board follows direct mode.
    0xFB,
];

/// [EXPERIMENTAL] Key table SteelSeries GG sends to the wired Apex Pro TKL 2023 (PID 0x1628).
/// Read from a USBPcap capture of GG (2026-10-14, firmware 1.19.7); order is GG's, count byte was
/// always 0x54. See docs/reconstructed/captures/apex-pro-tkl-2023.md.
pub(crate) const WIRED_2023_KEYS: &[u8] = &[
    0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B, 0x0C, 0x0D, 0x0E, 0x0F, 0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16,
    0x17, 0x18, 0x19, 0x1A, 0x1B, 0x1C, 0x1D, 0x1E, 0x1F, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x29, 0x2A,
    0x2B, 0x2C, 0x2D, 0x2E, 0x2F, 0x30, 0x33, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x3A, 0x3B, 0x3C, 0x3D, 0x3E, 0x3F,
    0x40, 0x41, 0x42, 0x43, 0x44, 0x45, 0x49, 0x4A, 0x4B, 0x4C, 0x4D, 0x4E, 0x4F, 0x50, 0x51, 0x52, 0xE0, 0xE1, 0xE2,
    0xE3, 0xE4, 0xE5, 0xE7, 0xF0, 0x28, 0x31, 0xE6,
];

/// [EXPERIMENTAL] Report-ID byte plus the 644 bytes GG puts on the wire for the wired 2023 model.
const WIRED_2023_PACKET_LENGTH: usize = 645;

/// OpenRGB's Gen 1 frame (`0x3A`, no init). Confirmed on the Apex Pro (2024) `0x1640`; [EXPERIMENTAL] on the
/// original Apex Pro, the Apex 5 (2024), the Apex Pro TKL (original) before Gen 3 firmware (tested upstream) and,
/// from a community fork's table, the Apex 5 and Apex 7 TKL.
pub(crate) const GEN1_FRAME: DirectFrame = DirectFrame {
    packet_id: CommandCode::ApexGen1Direct,
    length: APEX_2023_PACKET_LENGTH,
    keys: TKL_KEYS,
    init: false,
};
/// [EXPERIMENTAL] Wired Apex Pro TKL Gen 3 (`0x1642`, Cyberpunk `0x1660`, Steel `0x1662`): GG's `direct_write`
/// `00 40` in a 645-byte feature report over the 2024 TKL key table, and no `0x4B` init (GG sends none; specs
/// `apex_pro_tkl_2024*`, `base_apex_2022_wired`, 2026-12-09). Before that day the board got OpenRGB's 643-byte frame
/// after a `0x4B`. Untested.
pub(crate) const GEN3_FRAME: DirectFrame = DirectFrame {
    packet_id: CommandCode::Apex2023Direct,
    length: WIRED_2023_PACKET_LENGTH,
    keys: &caps::TKL_2024_LIGHTING_KEYS,
    init: false,
};

/// [EXPERIMENTAL] Report-ID byte plus the 641 bytes of a wireless Apex 2022 feature report (GG
/// `base_apex_2022_wireless`, `feature-report-size` 642).
const WIRELESS_PACKET_LENGTH: usize = 642;

/// [EXPERIMENTAL] The wireless Apex 2022 family's `direct_write`, built as `op | mask` (GG
/// `base_apex_2022_wireless`): `00 61` through the 2.4 GHz receiver (mask `0x40`), `00 21` over the cable (mask
/// `0x00`), in a 642-byte feature report, no init. The key table is the model's lighting layout. From GG 125's specs
/// (2026-12-09); before that day every one of these got `0x61` in 643 bytes after OpenRGB's `0x4B`, which on the
/// receiver is GG's `oled_reset_direct_write`. A community fork's comment reported `0x61` working over the cable on
/// the `0x1646`; GG sends `0x21` there. Untested.
const fn wireless(receiver: bool, keys: &'static [u8]) -> DirectFrame {
    DirectFrame {
        packet_id: if receiver {
            CommandCode::Apex2023DirectWireless
        } else {
            CommandCode::RgbControl
        },
        length: WIRELESS_PACKET_LENGTH,
        keys,
        init: false,
    }
}
/// Apex Pro TKL Wireless (2023): receiver `0x1630`, keyboard `0x1632`; the 2022 TKL layout (as the `0x1628`).
pub(crate) const WIRELESS_2023_RECEIVER_FRAME: DirectFrame = wireless(true, WIRED_2023_KEYS);
pub(crate) const WIRELESS_2023_CABLE_FRAME: DirectFrame = wireless(false, WIRED_2023_KEYS);
/// Apex Pro TKL Wireless Gen 3: receiver `0x1644`, keyboard `0x1646`; the 2024 TKL layout.
pub(crate) const WIRELESS_2024_RECEIVER_FRAME: DirectFrame = wireless(true, &caps::TKL_2024_LIGHTING_KEYS);
pub(crate) const WIRELESS_2024_CABLE_FRAME: DirectFrame = wireless(false, &caps::TKL_2024_LIGHTING_KEYS);
/// Apex Pro Mini Wireless: receiver `0x1624`, keyboard `0x1626`; the Mini layout.
pub(crate) const MINI_WIRELESS_RECEIVER_FRAME: DirectFrame = wireless(true, &MINI_LIGHTING_KEYS);
pub(crate) const MINI_WIRELESS_CABLE_FRAME: DirectFrame = wireless(false, &MINI_LIGHTING_KEYS);

/// [EXPERIMENTAL] Apex 9 TKL frame: `0x40` in 513 bytes (`apex_9_tkl`, `feature-report-size` 513), no init, over the
/// 2022 TKL layout the `0x1628` shares (`base_apex_2022_tkl_layout_lighting`). Untested.
pub(crate) const APEX_9_FRAME: DirectFrame = DirectFrame {
    packet_id: CommandCode::Apex2023Direct,
    length: APEX_9_PACKET_LENGTH,
    keys: WIRED_2023_KEYS,
    init: false,
};
/// [EXPERIMENTAL] The Mini prism-sync layout, US keys (GG specs `apex_pro_mini`, `apex_pro_mini_2024`, `apex_9_mini`,
/// `base_apex_2022_mini_layout_lighting`, 2026-11-11, via upstream).
pub(crate) const MINI_LIGHTING_KEYS: [u8; 61] = [
    0x29, 0x1E, 0x1F, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x2D, 0x2E, 0x2A, 0x2B, 0x14, 0x1A, 0x08, 0x15,
    0x17, 0x1C, 0x18, 0x0C, 0x12, 0x13, 0x2F, 0x30, 0x31, 0x39, 0x04, 0x16, 0x07, 0x09, 0x0A, 0x0B, 0x0D, 0x0E, 0x0F,
    0x33, 0x34, 0x28, 0xE1, 0x1D, 0x1B, 0x06, 0x19, 0x05, 0x11, 0x10, 0x36, 0x37, 0x38, 0xE5, 0xE0, 0xE3, 0xE2, 0x2C,
    0xE6, 0xE7, 0xF0, 0xE4,
];

/// [EXPERIMENTAL] Apex Pro Mini (`0x161E`), Apex Pro Mini (2024) (`0x1648`) and Apex 9 Mini (`0x1620`): the `0x40`
/// frame in the board's 513-byte feature report with the Mini layout, no `0x4B` init (GG specs, via upstream).
/// US layout only: ISO, UK and JP boards would light a nonexistent `0x31` and leave `0x32` / `0x64` dark. Untested
/// on hardware.
pub(crate) const MINI_FRAME: DirectFrame = DirectFrame {
    packet_id: CommandCode::Apex2023Direct,
    length: APEX_9_PACKET_LENGTH,
    keys: &MINI_LIGHTING_KEYS,
    init: false,
};
/// [EXPERIMENTAL] Wired Apex Pro TKL 2023 (`0x1628`): GG's key table and frame size, and no `0x4B` init, which the
/// GG capture never showed.
pub(crate) const WIRED_2023_FRAME: DirectFrame = DirectFrame {
    packet_id: CommandCode::Apex2023Direct,
    length: WIRED_2023_PACKET_LENGTH,
    keys: WIRED_2023_KEYS,
    init: false,
};

/// [EXPERIMENTAL] Slot order of the per-key tables in GG's 12,500-byte profile blob for the wired
/// Apex Pro TKL 2023 (PID 0x1628): index = slot, value = HID usage. Physical rows, left to right.
///
/// Source: GG USBPcap captures and GG's engine database (2026-10-14, firmware 1.19.7).
/// - Captured with a single-key edit: slots 1, 16, 24, 27, 29, 37, 41, 42, 44, 53, 55, 56, 57, 58, 60, 63-67.
/// - Matched as a set against GG's stored config: ISO/JIS keys (13, 40, 43, 54, 59, 61, 62; identity within
///   the set follows the JIS/ISO layout) and Tab/Caps (14, 28).
/// - Remaining slots follow the row order; slot 0 (grave) is the only key left for it.
///
/// The checksum at offset 12320 is solved (`apex_pro_tkl_2023_profile`), but writing the blob stays blocked:
/// no read-back command is known.
pub const WIRED_2023_PROFILE_SLOTS: [u8; 68] = [
    // ` 1 2 3 4 5 6 7 8 9 0 - = Yen
    0x35, 0x1E, 0x1F, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x2D, 0x2E, 0x89,
    // Tab Q W E R T Y U I O P [ ] \
    0x2B, 0x14, 0x1A, 0x08, 0x15, 0x17, 0x1C, 0x18, 0x0C, 0x12, 0x13, 0x2F, 0x30, 0x31,
    // Caps A S D F G H J K L ; ' ISO-# Enter
    0x39, 0x04, 0x16, 0x07, 0x09, 0x0A, 0x0B, 0x0D, 0x0E, 0x0F, 0x33, 0x34, 0x32, 0x28,
    // LShift ISO-\ Z X C V B N M , . / Ro RShift
    0xE1, 0x64, 0x1D, 0x1B, 0x06, 0x19, 0x05, 0x11, 0x10, 0x36, 0x37, 0x38, 0x87, 0xE5,
    // LCtrl LGui LAlt Muhenkan Space Henkan Kana RAlt RGui Fn RCtrl Backspace
    0xE0, 0xE3, 0xE2, 0x8B, 0x2C, 0x8A, 0x88, 0xE6, 0xE7, 0xF0, 0xE4, 0x2A,
];

/// [EXPERIMENTAL] Profile-blob offset of the actuation-point table (GG `hall_thresholds.h`).
/// Each per-key table has 70 slots; slots 68-69 are unused.
pub const PROFILE_ACTUATION_OFFSET: usize = 1084;
/// [EXPERIMENTAL] Reset point (GG `hall_thresholds.l`).
pub const PROFILE_RESET_OFFSET: usize = 1154;
/// [EXPERIMENTAL] Release mode (GG `release_mode`): 0 off, 2 Rapid Trigger, 3 Key Guard (2026-10-14 captures);
/// GG's `apex_pro_tkl_2022.lisp` also allows 4, meaning unknown. The Gen 3 schema F has only 0 and 2.
pub const PROFILE_RELEASE_MODE_OFFSET: usize = 1446;
/// [EXPERIMENTAL] Rapid Trigger sensitivity (GG `rapid_trigger_sensitivity`).
pub const PROFILE_RT_SENSITIVITY_OFFSET: usize = 1516;

/// [EXPERIMENTAL] Slot of an analog key in the wired 2023 profile tables, or `None` for keys
/// without one (Esc, F-row, navigation cluster).
pub fn profile_slot(usage: u8) -> Option<usize> {
    WIRED_2023_PROFILE_SLOTS.iter().position(|&u| u == usage)
}

/// [EXPERIMENTAL] One live analog-key setting for every analog key of the wired board (`0x1628`), sent as an
/// [`AnalogKeyCommand`]. From GG's spec (`apex_pro_tkl_2022`, 2026-10-24), via upstream; whether a setting
/// survives a power cycle is unknown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnalogSetting {
    /// Actuation of one layer at a distance in tenths of a mm (1..=40), or `None` for all-zero thresholds (the
    /// second layer read all zero upstream, which GG showed as no second actuation).
    Actuation { layer: HallLayer, tenths_mm: Option<u8> },
    /// Per-key thresholds of one layer as `(hid, h, l)`, exactly the 68 analog keys; see [`key_actuation_setting`].
    Thresholds { layer: HallLayer, keys: Vec<(u8, u8, u8)> },
    /// Release mode (0, 2, 3 or 4) of every analog key.
    ReleaseMode(u8),
    /// Rapid-trigger sensitivity of every analog key, in the spec's raw unit.
    RapidTriggerSensitivity(u8),
    /// Rapid tap on or off.
    RapidTap(bool),
    /// The full rapid-tap pair list; it replaces whatever pairs the board held.
    RapidTapPairs(Vec<RapidTapPair>),
}

impl AnalogSetting {
    /// The shape closest to what was tested on hardware upstream (not here; `0x1628`, 2026-10-25, one distance on every
    /// key): a primary-layer `38 61` frame with one distance from GG's table for every analog key. Upstream sent
    /// only `0.1 mm`; the other distances use the same frame and GG's own table. Per-key frames (`set-key`), the
    /// second layer and the other settings are `[EXPERIMENTAL]` and need unsafe mode.
    #[must_use]
    pub fn is_confirmed(&self) -> bool {
        matches!(
            self,
            Self::Actuation {
                layer: HallLayer::Primary,
                tenths_mm: Some(_)
            }
        )
    }
}

/// The analog keys in GG's frame order: `device-analog-hid-codes`, the profile slots sorted by HID usage.
fn analog_keys() -> [u8; 68] {
    let mut keys = WIRED_2023_PROFILE_SLOTS;
    keys.sort_unstable();
    keys
}

/// [EXPERIMENTAL] The report an [`AnalogSetting`] puts on the wire for the wired board, report-ID byte first, and
/// whether it is a feature report.
///
/// # Errors
///
/// Returns an error for a distance outside 0.1-4.0 mm, a bad mode, or a rapid-tap key without an analog switch.
pub fn analog_report(setting: &AnalogSetting) -> Result<(Vec<u8>, bool)> {
    let keys = analog_keys();
    let frame: Option<HallFrame>;
    let pairs: Vec<(u8, u8)>;
    let command = match setting {
        AnalogSetting::Actuation { .. } | AnalogSetting::Thresholds { .. } => {
            frame = hall_frame(setting)?;
            let (layer, triples) = frame.as_ref().ok_or_else(|| {
                crate::Error::InvalidConfig("an actuation setting without a threshold frame".to_string())
            })?;
            AnalogKeyCommand::HallThresholds {
                layer: *layer,
                keys: triples,
            }
        }
        AnalogSetting::ReleaseMode(value) | AnalogSetting::RapidTriggerSensitivity(value) => {
            pairs = keys.iter().map(|&hid| (hid, *value)).collect();
            if matches!(setting, AnalogSetting::ReleaseMode(_)) {
                AnalogKeyCommand::ReleaseMode(&pairs)
            } else {
                AnalogKeyCommand::RapidTriggerSensitivity(&pairs)
            }
        }
        AnalogSetting::RapidTap(on) => AnalogKeyCommand::RapidTapEnable(*on),
        AnalogSetting::RapidTapPairs(list) => {
            if let Some(hid) = list
                .iter()
                .flat_map(|p| [p.hid_1, p.hid_2])
                .find(|hid| profile_slot(*hid).is_none())
            {
                return Err(crate::Error::InvalidConfig(format!(
                    "HID usage {hid:#04x} has no analog switch on this board"
                )));
            }
            AnalogKeyCommand::RapidTapPairs(list)
        }
    };
    let mut buf = vec![0u8; command.report_len()];
    let size = HidReportBuilder::new(HidDeviceType::Keyboard).build_report(command, &mut buf)?;
    buf.truncate(size);
    Ok((buf, command.is_feature()))
}

/// Whether `(h, l)` is a step of GG's table, or the all-zero "no second actuation" pair on the second layer. A saved
/// or hand-built frame with any other pair is refused, so a damaged file never reaches the board.
fn is_known_pair(layer: HallLayer, h: u8, l: u8) -> bool {
    profile::ACTUATION_POINTS.contains(&(h, l)) || (layer == HallLayer::Second && (h, l) == (0, 0))
}

/// One layer's `(hid, h, l)` threshold entries.
type HallFrame = (HallLayer, Vec<(u8, u8, u8)>);

/// The full `(hid, h, l)` frame an actuation setting sends, in GG's key order; `None` for other settings.
fn hall_frame(setting: &AnalogSetting) -> Result<Option<HallFrame>> {
    match setting {
        AnalogSetting::Actuation { layer, tenths_mm } => {
            let (h, l) = tenths_mm.map_or(Ok((0, 0)), profile::actuation_raw)?;
            Ok(Some((*layer, analog_keys().iter().map(|&hid| (hid, h, l)).collect())))
        }
        AnalogSetting::Thresholds { layer, keys } => {
            let mut hids: Vec<u8> = keys.iter().map(|k| k.0).collect();
            hids.sort_unstable();
            if hids != analog_keys() {
                return Err(crate::Error::InvalidConfig(
                    "a threshold frame must list each of the 68 analog keys exactly once".to_string(),
                ));
            }
            if let Some(&(hid, h, l)) = keys.iter().find(|&&(_, h, l)| !is_known_pair(*layer, h, l)) {
                return Err(crate::Error::InvalidConfig(format!(
                    "threshold pair {h}/{l} for {hid:#04x} is not a step of GG's table"
                )));
            }
            let mut sorted = keys.clone();
            sorted.sort_unstable_by_key(|k| k.0);
            Ok(Some((*layer, sorted)))
        }
        _ => Ok(None),
    }
}

/// Apply per-key changes `(hid, tenths of a mm)` to a saved frame, keeping every other key as it was.
fn merge_actuation(base: &[(u8, u8, u8)], layer: HallLayer, changes: &[(u8, u8)]) -> Result<AnalogSetting> {
    let mut keys = base.to_vec();
    for &(hid, tenths_mm) in changes {
        let (h, l) = profile::actuation_raw(tenths_mm)?;
        let entry = keys.iter_mut().find(|k| k.0 == hid).ok_or_else(|| {
            crate::Error::InvalidConfig(format!("HID usage {hid:#04x} has no analog switch on this board"))
        })?;
        *entry = (hid, h, l);
    }
    let setting = AnalogSetting::Thresholds { layer, keys };
    hall_frame(&setting)?;
    Ok(setting)
}

/// [EXPERIMENTAL] A per-key actuation change for the wired board, merged onto the last threshold frame opengg sent
/// for `layer`. The board has no confirmed live read-back, so with no saved frame this refuses rather than guess the
/// other 67 keys: send `opengg actuation set <mm>` (all keys) first.
///
/// # Errors
///
/// Returns an error when no frame was saved, a key has no analog switch, or a distance is outside 0.1-4.0 mm.
pub fn key_actuation_setting(layer: HallLayer, changes: &[(u8, u8)]) -> Result<AnalogSetting> {
    key_actuation_setting_in(SentFrames::in_config().as_ref(), layer, changes)
}

/// [`key_actuation_setting`] against a given store, so tests need not touch the user's config directory.
fn key_actuation_setting_in(
    sent: Option<&SentFrames>,
    layer: HallLayer,
    changes: &[(u8, u8)],
) -> Result<AnalogSetting> {
    let base = sent.and_then(|sent| sent.thresholds(layer)).ok_or_else(|| {
        crate::Error::InvalidConfig(format!(
            "no saved {layer:?}-layer actuation frame: set every key once with `opengg actuation set <mm>{}` so \
             opengg knows the other keys' values",
            if layer == HallLayer::Second { " --second" } else { "" }
        ))
    })?;
    merge_actuation(&base, layer, changes)
}

/// Refuse an untested write unless unsafe mode is on.
fn require_unsafe_mode(what: &str) -> Result<()> {
    if crate::devices::whitelist::unsafe_mode() {
        Ok(())
    } else {
        Err(crate::Error::DeviceCommunication(format!(
            "{what} was never sent on hardware: it needs unsafe mode [EXPERIMENTAL]"
        )))
    }
}

/// What a Gen3 on-board profile read collected: the firmware poll answer, the 3-byte header of every chunk reply
/// (meaning unknown, recorded for the hardware check), and the reassembled profile blob.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gen3ProfileRead {
    pub firmware: Option<String>,
    pub headers: Vec<Vec<u8>>,
    pub data: Vec<u8>,
}

impl Gen3ProfileRead {
    /// Whether the blob's stored checksum at offset 12320 matches its contents.
    pub fn checksum_ok(&self) -> bool {
        profile::checksum_matches(&self.data)
    }
}

/// The chunk requests of a slot read, in order: `PROFILE_LEN / 500` = 25 chunks.
///
/// # Errors
///
/// Returns an error for a slot outside 0-4.
pub fn gen3_read_requests(slot: u8) -> Result<Vec<crate::devices::hid_reports::Gen3ProfileReadCommand>> {
    use crate::devices::hid_reports::Gen3ProfileReadCommand;
    if slot >= Gen3ProfileReadCommand::SLOTS {
        return Err(crate::Error::InvalidConfig(format!(
            "profile slot {slot} out of range 0-{}",
            Gen3ProfileReadCommand::SLOTS - 1
        )));
    }
    let chunk = usize::from(Gen3ProfileReadCommand::CHUNK_LEN);
    Ok((0..profile::PROFILE_LEN.div_ceil(chunk))
        .map(|i| Gen3ProfileReadCommand {
            fs_id: Gen3ProfileReadCommand::FIRST_PROFILE_FS + slot,
            size: Gen3ProfileReadCommand::CHUNK_LEN,
            offset: (i * chunk) as u32,
        })
        .collect())
}

/// Split chunk replies (report-ID byte first, as hidapi returns them) into their headers and the blob.
fn assemble_gen3_replies(replies: &[Vec<u8>]) -> Result<(Vec<Vec<u8>>, Vec<u8>)> {
    use crate::devices::hid_reports::Gen3ProfileReadCommand;
    let head = Gen3ProfileReadCommand::REPLY_HEADER_LEN;
    let chunk = usize::from(Gen3ProfileReadCommand::CHUNK_LEN);
    let mut headers = Vec::with_capacity(replies.len());
    let mut data = Vec::with_capacity(profile::PROFILE_LEN);
    for (i, reply) in replies.iter().enumerate() {
        let body = reply.get(head..head + chunk).ok_or_else(|| {
            crate::Error::DeviceCommunication(format!(
                "profile read chunk {i}: reply of {} bytes, needs {}",
                reply.len(),
                head + chunk
            ))
        })?;
        // GG's captured chunk replies all start `00 83 00` (report ID, command echo, status 0).
        if reply[1] != CommandCode::OnboardBufferRead as u8 || reply[2] != 0 {
            return Err(crate::Error::DeviceCommunication(format!(
                "profile read chunk {i}: reply header {:02x} {:02x} {:02x}, expected 00 83 00",
                reply[0], reply[1], reply[2]
            )));
        }
        headers.push(reply[..head].to_vec());
        data.extend_from_slice(body);
    }
    data.truncate(profile::PROFILE_LEN);
    Ok((headers, data))
}

/// The macro chunk requests of a full read, in order: 16 chunks of 150 events.
pub fn macro_read_requests() -> Vec<MacroReadCommand> {
    let chunks =
        MacroReadCommand::DATA_LEN / (usize::from(MacroReadCommand::CHUNK_EVENTS) * MacroReadCommand::EVENT_LEN);
    (0..chunks as u16)
        .map(|i| MacroReadCommand {
            offset_events: i * MacroReadCommand::CHUNK_EVENTS,
            len_events: MacroReadCommand::CHUNK_EVENTS,
        })
        .collect()
}

/// The 9600 bytes of macro data behind the 7-byte header of each chunk reply.
fn macro_data(replies: &[Vec<u8>]) -> Result<Vec<u8>> {
    let head = MacroReadCommand::REPLY_HEADER_LEN;
    let chunk = usize::from(MacroReadCommand::CHUNK_EVENTS) * MacroReadCommand::EVENT_LEN;
    let mut data = Vec::with_capacity(MacroReadCommand::DATA_LEN);
    for (i, reply) in replies.iter().enumerate() {
        if reply.len() != PROFILE_CHUNK_REPORT_SIZE || reply[1] != MacroReadCommand::WIRE_BYTE {
            return Err(crate::Error::DeviceCommunication(format!(
                "macro chunk {i}: not a B7 answer ({} bytes, header {:02x?})",
                reply.len(),
                &reply[..reply.len().min(head)]
            )));
        }
        data.extend_from_slice(&reply[head..head + chunk]);
    }
    if data.len() != MacroReadCommand::DATA_LEN {
        return Err(crate::Error::DeviceCommunication(format!(
            "macro read collected {} bytes, expected {}",
            data.len(),
            MacroReadCommand::DATA_LEN
        )));
    }
    Ok(data)
}

/// The id in a layout or region answer, `None` when `reply` is not that answer, `Err` when its error byte is set.
/// Treating a non-zero error byte as a failure is an assumption: the spec declares the byte's values as `0 1`
/// without saying which is which.
fn device_query_answer(reply: &[u8], query: DeviceQueryCommand) -> Option<Result<u8>> {
    let (error, id) = query.parse_answer(reply)?;
    Some(if error == 0 {
        Ok(id)
    } else {
        Err(crate::Error::DeviceCommunication(format!(
            "{query:?} query answered with error byte {error:#04x}"
        )))
    })
}

/// A command built into a report (report-ID byte first) of `len` bytes.
fn command_report(command: impl HidCommand, len: usize) -> Result<Vec<u8>> {
    let mut buf = vec![0u8; len];
    let size = HidReportBuilder::new(HidDeviceType::Keyboard).build_report(command, &mut buf)?;
    buf.truncate(size);
    Ok(buf)
}

/// Whether a firmware version (`1.19.7`, `V1.19.7`, ...) is 1.19.7 or newer, OpenRGB's Gen 3 cut-off. Applies only
/// to an [`FirmwareReply::Echoed`] answer: Gen 1 firmware numbers (`4.8.1`) are above the cut-off too.
fn is_gen3_firmware(version: &str) -> bool {
    let digits = version.trim_start_matches(|c: char| !c.is_ascii_digit());
    let mut parts = digits.split('.').map(|p| {
        p.chars()
            .take_while(char::is_ascii_digit)
            .collect::<String>()
            .parse::<u32>()
            .ok()
    });
    match (parts.next().flatten(), parts.next().flatten(), parts.next().flatten()) {
        (Some(major), Some(minor), Some(patch)) => (major, minor, patch) >= (1, 19, 7),
        _ => false,
    }
}

/// A `90 00` firmware answer, told apart by its shape as OpenRGB's `GetVersion` does (from upstream).
#[derive(Debug, Clone, PartialEq, Eq)]
enum FirmwareReply {
    /// `[report ID] 90 <err> <ASCII>`: Gen 2+ firmware echoes the command (OpenRGB's `GetVersion`; no echo is
    /// recorded on hardware in this repository).
    Echoed(String),
    /// NUL-padded ASCII with no echo: Gen 1 firmware, which takes the legacy frame whatever its number (Apex Pro
    /// TKL `0x1614` answered `4.8.1` and took `0x3A`, upstream, Linux, 2026-12-02; Apex 7 `0x1612` `4.16.8`).
    Bare(String),
}

impl FirmwareReply {
    fn version(&self) -> &str {
        match self {
            Self::Echoed(v) | Self::Bare(v) => v,
        }
    }

    /// Whether the board runs Gen 3 firmware, which takes the Gen 3 direct frame.
    fn is_gen3(&self) -> bool {
        matches!(self, Self::Echoed(v) if is_gen3_firmware(v))
    }
}

/// Parse a `90` answer. hidapi may or may not keep the report-ID byte, so the echoed command byte is taken at index
/// 0 or 1 only (an unrelated report with a `90` further in is not an answer) and a bare one may start behind a `00`. GG treats a version starting with `@` (0x40) as an error
/// answer.
fn parse_firmware_reply(reply: &[u8]) -> Option<FirmwareReply> {
    use crate::devices::keyboards::protocol::macho::profile::parse_firmware_version;
    let bare = reply.strip_prefix(&[0x00]).unwrap_or(reply);
    if bare.first().is_some_and(u8::is_ascii_digit) {
        return parse_firmware_version(bare).map(FirmwareReply::Bare);
    }
    let echo = CommandCode::OnboardFirmwareVersion as u8;
    let at = reply.iter().take(2).position(|&b| b == echo)?;
    parse_firmware_version(reply.get(at + 2..)?)
        .filter(|v| !v.starts_with('@'))
        .map(FirmwareReply::Echoed)
}

/// Colour of `usage` in a per-key request (last entry wins), else its colour in `previous`, else black.
fn per_key_color(key_colors: &[(u8, Color)], previous: &[(u8, Color)], usage: u8) -> Color {
    [key_colors, previous]
        .into_iter()
        .find_map(|list| list.iter().rev().find(|(k, _)| *k == usage))
        .map_or(Color::BLACK, |(_, c)| *c)
}

/// The last-sent frames: what opengg last sent these boards, kept in a directory because they have no read-back,
/// so it is the only base a per-key change can be merged onto (a frame carries every key). From upstream.
/// shortcut: only knows what opengg sent; GG or on-board changes since then are invisible, upgrade if a
/// read-back is confirmed on hardware.
///
/// Upstream also keeps the software brightness here. Not ported: the daemon and the app scale colours themselves
/// before they reach the board, so a saved level would dim their frames a second time.
pub(crate) struct SentFrames(std::path::PathBuf);

impl SentFrames {
    /// The store in opengg's config directory; `None` when the platform has none.
    pub(crate) fn in_config() -> Option<Self> {
        crate::config::Config::config_dir().map(Self)
    }

    /// The requested (unscaled by brightness) `(usage, colour)` entries of the last direct frame sent to
    /// `product_id`; empty when none was saved.
    fn colours(&self, product_id: u16) -> Vec<(u8, Color)> {
        self.load(&Self::colours_name(product_id))
            .map(|bytes| parse_last_frame(&bytes))
            .unwrap_or_default()
    }

    fn save_colours(&self, product_id: u16, entries: &[(u8, Color)]) {
        let bytes: Vec<u8> = entries.iter().flat_map(|(u, c)| [*u, c.r, c.g, c.b]).collect();
        self.save(&Self::colours_name(product_id), &bytes);
    }

    /// The last `(hid, h, l)` threshold frame sent for `layer` of the wired board; `None` unless it holds exactly
    /// the 68 analog keys.
    fn thresholds(&self, layer: HallLayer) -> Option<Vec<(u8, u8, u8)>> {
        let bytes = self.load(&Self::thresholds_name(layer))?;
        let frame: Vec<_> = bytes.as_chunks::<3>().0.iter().map(|e| (e[0], e[1], e[2])).collect();
        let valid = frame.len() == analog_keys().len() && frame.iter().all(|&(_, h, l)| is_known_pair(layer, h, l));
        if !valid {
            tracing::warn!("ignoring the saved {layer:?}-layer actuation frame: it is not a frame opengg sent");
        }
        valid.then_some(frame)
    }

    fn save_thresholds(&self, layer: HallLayer, frame: &[(u8, u8, u8)]) {
        let bytes: Vec<u8> = frame.iter().flat_map(|&(hid, h, l)| [hid, h, l]).collect();
        self.save(&Self::thresholds_name(layer), &bytes);
    }

    fn thresholds_name(layer: HallLayer) -> String {
        format!(
            "actuation-{:04x}-layer{:02x}.bin",
            product_ids::APEX_PRO_TKL_2023,
            layer as u8
        )
    }

    /// The same file name as before the store existed, so a saved frame is still found.
    fn colours_name(product_id: u16) -> String {
        format!("direct-frame-{product_id:04x}.bin")
    }

    pub(crate) fn load(&self, name: &str) -> Option<Vec<u8>> {
        std::fs::read(self.0.join(name)).ok()
    }

    /// Best effort: a failed save only costs the next per-key change its merge base, so it is logged and not
    /// propagated.
    pub(crate) fn save(&self, name: &str, bytes: &[u8]) {
        let path = self.0.join(name);
        let saved = std::fs::create_dir_all(&self.0)
            .map_err(crate::Error::from)
            .and_then(|()| crate::fs_utils::secure_write(&path, bytes));
        if let Err(e) = saved {
            tracing::warn!("Could not save {}: {e}", path.display());
        }
    }
}

fn parse_last_frame(bytes: &[u8]) -> Vec<(u8, Color)> {
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|e| (e[0], Color::new(e[1], e[2], e[3])))
        .collect()
}

/// Apex Pro TKL 2023 implementation; also drives the other models that take direct-mode lighting
/// frames as feature reports (Gen 3, and `[EXPERIMENTAL]` the original Apex Pro).
pub struct ApexProTkl2023 {
    inner: GenericKeyboard,
    initialized_new_protocol: bool,
    /// Firmware poll result for the models whose frame depends on it: `None` until polled, then whether the
    /// firmware is Gen 3 (1.19.7 or newer, echoed answer).
    gen3_firmware: Option<bool>,
    /// Software brightness (0-100) applied to every direct frame; see `set_direct_brightness`.
    brightness: u8,
    /// Where the last frame sent is kept; `None` in tests and where the platform has no config directory.
    sent: Option<SentFrames>,
}

impl ApexProTkl2023 {
    /// Product ID for Apex Pro TKL 2023.
    pub const PRODUCT_ID: u16 = 0x1628;

    /// Create from a generic keyboard.
    pub fn new(keyboard: GenericKeyboard) -> Self {
        if keyboard_model(keyboard.info().product_id).is_some_and(|m| m.us_key_table_without_layout_query) {
            tracing::warn!(
                "{} direct lighting supports US layouts only; layout detection is unavailable. \
                 ISO/UK/JP layouts may leave keys unlit or address nonexistent keys",
                keyboard.info().name
            );
        }
        Self {
            inner: keyboard,
            initialized_new_protocol: false,
            gen3_firmware: None,
            brightness: 100,
            sent: SentFrames::in_config(),
        }
    }

    /// Create for wireless model without a hidapi device handle.
    /// Uses raw hidraw feature reports only.
    pub fn new_wireless_raw(info: DeviceInfo) -> Self {
        Self::new(GenericKeyboard::new_without_device(info))
    }

    /// Whether this device uses the new 2023 per-key direct protocol.
    fn uses_new_protocol(&self) -> bool {
        self.direct_packet_id().is_some()
    }

    /// The direct frame of this model's [`KeyboardModel`](crate::devices::keyboards::models::KeyboardModel) row, or
    /// `None` when the model has no direct frame.
    fn model_frame(&self) -> Option<DirectFrame> {
        let lighting = keyboard_model(self.inner.info().product_id)?.direct?;
        Some(lighting.frame(self.gen3_firmware == Some(true)))
    }

    /// [EXPERIMENTAL] Poll the firmware once on the models whose frame depends on it (`90 00`, confirmed answered on
    /// the Apex 7 `0x1612` and, upstream, the Apex Pro TKL `0x1614`); a failed or unparsable poll keeps the legacy
    /// frame, as OpenRGB does.
    fn probe_firmware(&mut self) {
        let polls = keyboard_model(self.inner.info().product_id)
            .and_then(|m| m.direct)
            .is_some_and(|d| d.probes_firmware());
        if self.gen3_firmware.is_some() || !polls {
            return;
        }
        let reply = self.poll_firmware_reply();
        let gen3 = reply.as_ref().is_some_and(FirmwareReply::is_gen3);
        tracing::info!("firmware {reply:?}: Gen 3 protocol {gen3}");
        self.gen3_firmware = Some(gen3);
    }

    fn poll_firmware_reply(&self) -> Option<FirmwareReply> {
        use crate::devices::hid_reports::OnboardFirmwareVersionCommand;
        let mut buf = [0u8; KEYBOARD_REPORT_SIZE];
        let poll = HidReportBuilder::new(HidDeviceType::Keyboard)
            .build_report(OnboardFirmwareVersionCommand::KEYBOARD, &mut buf)
            .and_then(|size| self.inner.write_profile_packet(&buf[..size]))
            .and_then(|()| self.inner.read_profile_input_packet(KEYBOARD_REPORT_SIZE, 200));
        match poll {
            Ok(reply) => reply.as_deref().and_then(parse_firmware_reply),
            Err(e) => {
                tracing::warn!("firmware poll failed: {e}");
                None
            }
        }
    }

    /// The frame to build. Models without a direct frame never send one (every sender checks `uses_new_protocol`);
    /// the Gen 3 fallback only keeps the helpers total.
    fn frame(&self) -> DirectFrame {
        self.model_frame().unwrap_or(GEN3_FRAME)
    }

    /// Whether the 0x4B init report has to precede the first direct frame.
    fn needs_init(&self) -> bool {
        self.frame().init
    }

    fn direct_keys(&self) -> &'static [u8] {
        self.frame().keys
    }

    fn direct_packet_length(&self) -> usize {
        self.frame().length
    }

    /// Direct-mode packet ID, or `None` if the model has no direct frame. GG's specs give `0x61` through a wireless
    /// receiver, `0x21` over the cable of a wireless board and `0x40` on the wired 2022 boards.
    fn direct_packet_id(&self) -> Option<CommandCode> {
        self.model_frame().map(|f| f.packet_id)
    }

    /// Send the 0x4B initialization feature report required by new protocol.
    fn ensure_new_protocol_init(&mut self) -> Result<()> {
        self.probe_firmware();
        if self.initialized_new_protocol || !self.needs_init() {
            return Ok(());
        }
        let mut buf = vec![0u8; DirectInitCommand::REPORT_SIZE];
        let size = HidReportBuilder::new(HidDeviceType::Keyboard).build_report(DirectInitCommand, &mut buf)?;
        self.inner.send_feature(&buf[..size], size)?;
        // The controller needs a moment before it will honour direct-mode packets.
        std::thread::sleep(std::time::Duration::from_millis(50));
        self.initialized_new_protocol = true;
        tracing::info!("Sent Apex 2023 new protocol init (0x4B)");
        Ok(())
    }

    /// Send one direct-mode feature report covering every key in `direct_keys()`.
    fn send_direct_frame(&mut self, color_for: impl Fn(u8) -> Color) -> Result<()> {
        self.ensure_new_protocol_init()?;
        let entries = self.direct_entries(color_for);
        let buf = self.frame_for(&entries)?;
        self.inner.send_feature(&buf, buf.len())?;
        self.save_last_frame(&entries);
        Ok(())
    }

    /// Remember the requested (unscaled) entries of a frame that reached the board, so repeated
    /// brightness changes do not compound.
    fn save_last_frame(&self, entries: &[(u8, Color)]) {
        if let Some(sent) = &self.sent {
            sent.save_colours(self.inner.info().product_id, entries);
        }
    }

    fn load_last_frame(&self) -> Vec<(u8, Color)> {
        self.sent
            .as_ref()
            .map(|sent| sent.colours(self.inner.info().product_id))
            .unwrap_or_default()
    }

    /// One entry per key in `direct_keys()`, in table order.
    fn direct_entries(&self, color_for: impl Fn(u8) -> Color) -> Vec<(u8, Color)> {
        self.direct_keys()
            .iter()
            .map(|&usage| (usage, color_for(usage)))
            .collect()
    }

    /// Frame for `entries` with the software brightness applied.
    fn frame_for(&self, entries: &[(u8, Color)]) -> Result<Vec<u8>> {
        let factor = f32::from(self.brightness) / 100.0;
        let shown: Vec<(u8, Color)> = entries.iter().map(|(u, c)| (*u, c.scale(factor))).collect();
        let command = DirectFrameCommand {
            packet: self.frame().packet_id,
            report_len: self.direct_packet_length(),
            entries: &shown,
        };
        let mut buf = vec![0u8; command.report_len];
        let size = HidReportBuilder::new(HidDeviceType::Keyboard).build_report(command, &mut buf)?;
        buf.truncate(size);
        Ok(buf)
    }

    /// [EXPERIMENTAL] No brightness command is known for the direct models (GG scales colours in
    /// software), so remember the level and resend the last frame at it; later frames are scaled too.
    /// shortcut: the level lives in this process only, so a later `opengg` run sends full-brightness
    /// colours until it sets brightness again; upgrade by persisting it next to the last frame once
    /// the daemon stops pre-scaling through `RgbController`.
    fn set_direct_brightness(&mut self, level: u8) -> Result<()> {
        self.brightness = level.min(100);
        let previous = self.load_last_frame();
        if previous.is_empty() {
            tracing::warn!("No saved frame to dim; the level applies to the next frame");
            return Ok(());
        }
        self.send_direct_frame(|usage| per_key_color(&[], &previous, usage))
    }

    /// Send per-key direct RGB using the new 643-byte feature report protocol.
    fn send_direct_rgb_new_protocol(&mut self, color: Color) -> Result<()> {
        self.send_direct_frame(|_| color)
    }

    /// [EXPERIMENTAL] Per-key colours as one direct frame. A frame replaces every key and the board has
    /// no known read-back, so unlisted keys keep the colour of the last frame opengg sent (black if none).
    fn send_direct_key_colors(&mut self, key_colors: &[(u8, Color)]) -> Result<()> {
        for (usage, _) in key_colors.iter().filter(|(u, _)| !self.direct_keys().contains(u)) {
            tracing::warn!("HID usage {usage:#04x} is not addressable in direct mode; skipped");
        }
        if !key_colors.iter().any(|(usage, _)| self.direct_keys().contains(usage)) {
            return Err(crate::Error::DeviceCommunication(
                "None of the requested keys is addressable in direct mode".to_string(),
            ));
        }
        let previous = self.load_last_frame();
        if previous.is_empty() {
            tracing::warn!("No saved frame; keys not named are sent black");
        }
        self.send_direct_frame(|usage| per_key_color(key_colors, &previous, usage))
    }

    /// Set actuation point for all keys (global).
    /// Value is in 0.1mm increments (e.g. 4 = 0.4mm, 36 = 3.6mm).
    /// Send actuation command and update cache
    fn send_actuation_command(&mut self, command: ActuationCommand) -> Result<()> {
        // [EXPERIMENTAL] `0x2D` is a guess. While the generic write doubled the report ID no board ever received it;
        // now it arrives as sent, so it is kept off the Apex Pro 2024, whose actuation is written in its on-board
        // profile (the Keybind page).
        if self.inner.info().product_id == product_ids::APEX_PRO_2024 {
            return Err(crate::Error::DeviceCommunication(
                "the Apex Pro 2024 sets actuation in its on-board profile: use the Keybind page".to_string(),
            ));
        }
        let report_builder = HidReportBuilder::new(HidDeviceType::Keyboard);
        let mut buffer = [0u8; KEYBOARD_REPORT_SIZE];
        let size = report_builder.build_report(command.clone(), &mut buffer)?;
        self.inner.send_raw(&buffer[..size])?;
        self.inner.update_cached_actuation_point(command.actuation_point);
        Ok(())
    }

    /// On the wired `0x1628` this sends the spec's live hall thresholds for every analog key (0.1-4.0 mm); elsewhere
    /// the unverified `0x2D` guess.
    pub fn set_actuation_point(&mut self, value: u8) -> Result<()> {
        if caps::model_caps(self.inner.info().product_id).is_some_and(|caps| caps.can_set_actuation_live) {
            self.send_analog_setting(&AnalogSetting::Actuation {
                layer: HallLayer::Primary,
                tenths_mm: Some(value),
            })?;
            self.inner.update_cached_actuation_point(value);
            return Ok(());
        }
        let command = ActuationCommand::new(value);
        command.validate()?;
        self.send_actuation_command(command)
    }

    /// The capability row of this keyboard when `allowed` holds for it; otherwise an error that says `what` is
    /// refused and `why`, before anything is sent. Models without a row (the Apex Pro (2024) among them) are always
    /// refused.
    fn require_caps(
        &self,
        what: &str,
        allowed: impl Fn(&caps::ModelCaps) -> bool,
        why: &str,
    ) -> Result<&'static caps::ModelCaps> {
        let product_id = self.inner.info().product_id;
        match caps::model_caps(product_id) {
            Some(row) if allowed(row) => Ok(row),
            Some(_) => Err(crate::Error::DeviceCommunication(format!(
                "{what} is not supported on {product_id:#06x}: {why} [EXPERIMENTAL]"
            ))),
            None => Err(crate::Error::DeviceCommunication(format!(
                "{what} is not supported on {product_id:#06x}: no capability row for this model"
            ))),
        }
    }

    /// Send a report (report-ID byte first) as a feature report or as an output report, bytes as given.
    fn send_report(&mut self, report: &[u8], feature: bool) -> Result<()> {
        if feature {
            self.inner.send_feature(report, report.len())
        } else {
            self.inner.write_profile_packet(report)
        }
    }

    /// [EXPERIMENTAL] Send one live analog-key setting, see [`AnalogSetting`]. Wired `0x1628` only; anything but a
    /// primary-layer actuation frame also needs unsafe mode. Returns the board's `38 ...` answer if one arrives
    /// (rapid tap was captured answering `38 00 66`); what other answers mean is unknown, so it is only reported.
    pub fn send_analog_setting(&mut self, setting: &AnalogSetting) -> Result<Option<Vec<u8>>> {
        self.require_caps(
            "a live analog-key setting",
            |caps| caps.can_set_actuation_live,
            "its raw hall-threshold table or report size is not the wired 0x1628's, or it has no analog keys",
        )?;
        if !setting.is_confirmed() && !crate::devices::whitelist::unsafe_mode() {
            return Err(crate::Error::DeviceCommunication(
                "only one actuation distance for every key was tested on hardware (upstream, not here); single keys, the second layer, \
                 release mode, rapid trigger and rapid tap need unsafe mode [EXPERIMENTAL]"
                    .to_string(),
            ));
        }
        let (report, feature) = analog_report(setting)?;
        self.send_report(&report, feature)?;
        if let (Some((layer, frame)), Some(sent)) = (hall_frame(setting)?, &self.sent) {
            sent.save_thresholds(layer, &frame);
        }
        Ok(self.analog_reply())
    }

    /// First `0x38` input report within about 300 ms. A failed read only loses the diagnostic: the setting was
    /// already sent.
    fn analog_reply(&self) -> Option<Vec<u8>> {
        for _ in 0..3 {
            match self.inner.read_profile_input_packet(KEYBOARD_REPORT_SIZE, 100) {
                Ok(Some(reply)) if reply.first() == Some(&(CommandCode::AnalogKeys as u8)) => return Some(reply),
                Ok(Some(_)) => {}
                Ok(None) => return None,
                Err(e) => {
                    tracing::debug!("No analog-key answer read: {e}");
                    return None;
                }
            }
        }
        None
    }

    /// [EXPERIMENTAL] Send one display command (leave direct mode, OLED write, on-board OLED image or reset). Wired
    /// `0x1628` only, tested upstream (2026-11-10), not here. The on-board image is kept by the board, so it also
    /// needs unsafe mode.
    pub fn send_display_command(&mut self, command: Apex2022DisplayCommand<'_>) -> Result<()> {
        let family = crate::devices::keyboards::oled::oled_family(self.inner.info().product_id);
        match command {
            Apex2022DisplayCommand::ClearDirect => self
                .require_caps(
                    "the direct-mode release",
                    |caps| caps.can_restore_onboard_lighting,
                    "its `clear_direct_write` report was only tested on the 0x1628",
                )
                .map(|_| ())?,
            Apex2022DisplayCommand::OnboardImage(_) => self
                .require_caps(
                    "the on-board OLED image",
                    |caps| caps.oled == caps::OledImage::RowMajor,
                    "it was only written upstream on the 0x1628",
                )
                .map(|_| ())?,
            // `[EXPERIMENTAL]` The picture is sent in the bytes the caller laid out for the model (see
            // `oled::show`): row-major on the `0x1628`, column-packed on the 2024 TKLs.
            Apex2022DisplayCommand::Oled(_) | Apex2022DisplayCommand::OledReset => {
                if family != Some(crate::devices::keyboards::oled::OledFamily::DirectWrite) {
                    return Err(crate::Error::DeviceCommunication(
                        "`1F 81` / `1F 82` are the OLED commands of the wired 2022 TKLs only".to_string(),
                    ));
                }
            }
            Apex2022DisplayCommand::WirelessOled { .. } | Apex2022DisplayCommand::WirelessOledReset { .. } => {
                if family != Some(crate::devices::keyboards::oled::OledFamily::Wireless) {
                    return Err(crate::Error::DeviceCommunication(
                        "`0A` / `0B` are the OLED commands of the wireless TKLs only".to_string(),
                    ));
                }
            }
        }
        if command.is_persistent() && !crate::devices::whitelist::unsafe_mode() {
            return Err(crate::Error::DeviceCommunication(
                "the on-board OLED image is kept by the keyboard and was never written from OpenGG: it needs unsafe \
                 mode [EXPERIMENTAL]"
                    .to_string(),
            ));
        }
        let mut buf = vec![0u8; PROFILE_CHUNK_REPORT_SIZE];
        let size = HidReportBuilder::new(HidDeviceType::Keyboard).build_report(command, &mut buf)?;
        self.send_report(&buf[..size], command.is_feature())
    }

    /// `[EXPERIMENTAL]` The `90 00` firmware poll (GG `fw_version`); `Ok(None)` when the board does not answer.
    /// Wired `0x1628` only.
    pub fn poll_firmware_version(&self) -> Result<Option<String>> {
        self.require_caps(
            "the firmware poll",
            |caps| caps.can_run_gen3_commands,
            "only the 0x1628 was polled (upstream)",
        )?;
        Ok(self.poll_firmware_reply().map(|reply| reply.version().to_owned()))
    }

    /// `[EXPERIMENTAL]` Assign the SteelSeries (meta) key (`00 35 <hid>`). Wired `0x1628` only, never sent on
    /// hardware, persistence unknown: needs unsafe mode.
    pub fn meta_key(&mut self, hid: u8) -> Result<()> {
        self.require_caps(
            "the meta-key assignment",
            |caps| caps.can_set_meta_key,
            "not built for this board",
        )?;
        require_unsafe_mode("the meta-key assignment")?;
        self.send_report(&command_report(MetaToggleCommand { hid }, KEYBOARD_REPORT_SIZE)?, false)
    }

    /// `[EXPERIMENTAL]` Physical layout id (`F2`). GG sends this at startup on this board.
    pub fn device_layout(&mut self) -> Result<u8> {
        self.query_device(DeviceQueryCommand::Layout)
    }

    /// `[EXPERIMENTAL]` Region id (`F5`). GG sends this at startup on this board.
    pub fn device_region(&mut self) -> Result<u8> {
        self.query_device(DeviceQueryCommand::Region)
    }

    /// `[EXPERIMENTAL]` **Writes flash**: set the region id (`00 75 <region>`). Wired `0x1628` only, never sent on
    /// hardware: needs unsafe mode.
    pub fn write_region(&mut self, region: u8) -> Result<()> {
        self.require_caps(
            "the region write",
            |caps| caps.can_write_region,
            "not built for this board",
        )?;
        require_unsafe_mode("the region write")?;
        self.send_report(
            &command_report(RegionWriteCommand { region }, KEYBOARD_REPORT_SIZE)?,
            false,
        )
    }

    /// `[EXPERIMENTAL]` The 9600 bytes of on-board macro data (16 `B7` chunk reads). Read only. Wired `0x1628`
    /// only; tested upstream (2026-11-11), not here.
    pub fn read_macro_data(&mut self) -> Result<Vec<u8>> {
        self.require_caps(
            "the macro data read",
            |caps| caps.can_run_gen3_commands && caps.macro_data_size == MacroReadCommand::DATA_LEN,
            "its feature report or macro data size is not the 0x1628's",
        )?;
        let gap = std::time::Duration::from_millis(crate::devices::hid_reports::Gen3ProfileReadCommand::COMMAND_GAP_MS);
        let mut replies = Vec::new();
        for request in macro_read_requests() {
            std::thread::sleep(gap);
            self.send_report(&command_report(request, PROFILE_CHUNK_REPORT_SIZE)?, true)?;
            std::thread::sleep(gap);
            replies.push(
                self.inner
                    .read_profile_feature_packet(0x00, PROFILE_CHUNK_REPORT_SIZE)?,
            );
        }
        macro_data(&replies)
    }

    /// Send a layout or region query (output report) and take the first input report that carries its answer.
    fn query_device(&mut self, query: DeviceQueryCommand) -> Result<u8> {
        self.require_caps(
            "the layout/region query",
            |caps| caps.can_run_gen3_commands,
            "only the 0x1628 was queried (upstream)",
        )?;
        self.send_report(&command_report(query, KEYBOARD_REPORT_SIZE)?, false)?;
        for _ in 0..5 {
            let Some(reply) = self.inner.read_profile_input_packet(KEYBOARD_REPORT_SIZE, 500)? else {
                break;
            };
            if let Some(answer) = device_query_answer(&reply, query) {
                return answer;
            }
        }
        Err(crate::Error::DeviceCommunication(format!(
            "no answer to the {query:?} query"
        )))
    }

    /// Read one on-board profile slot (0-4) with the spec's `83 01` chunk read. Read only: nothing here writes to
    /// the board; a `90 00` firmware poll goes first. `[EXPERIMENTAL]`: tested upstream on `0x1628` (fw 1.19.7,
    /// 2026-11-10), not here; never on the 2024 TKLs.
    pub fn read_gen3_profile(&mut self, slot: u8) -> Result<Gen3ProfileRead> {
        use crate::devices::hid_reports::Gen3ProfileReadCommand;
        self.require_caps(
            "the Gen3 on-board profile read",
            |caps| caps.can_read_profile,
            "its on-board profile is not the 0x1628's 12,500-byte blob",
        )?;
        let requests = gen3_read_requests(slot)?;
        let gap = std::time::Duration::from_millis(Gen3ProfileReadCommand::COMMAND_GAP_MS);
        let firmware = self.poll_firmware_reply().map(|reply| reply.version().to_owned());
        let builder = HidReportBuilder::new(HidDeviceType::Keyboard);
        let mut replies = Vec::with_capacity(requests.len());
        for request in requests {
            std::thread::sleep(gap);
            let mut buf = vec![0u8; PROFILE_CHUNK_REPORT_SIZE];
            let size = builder.build_report(request, &mut buf)?;
            self.inner.send_feature(&buf[..size], size)?;
            std::thread::sleep(gap);
            replies.push(
                self.inner
                    .read_profile_feature_packet(0x00, PROFILE_CHUNK_REPORT_SIZE)?,
            );
        }
        let (headers, data) = assemble_gen3_replies(&replies)?;
        Ok(Gen3ProfileRead {
            firmware,
            headers,
            data,
        })
    }

    /// Set actuation point in millimeters.
    /// Precision is limited to 0.1mm increments.
    pub fn set_actuation_point_mm(&mut self, mm: f32) -> Result<()> {
        let command = ActuationCommand::from_mm(mm);
        self.set_actuation_point(command.actuation_point)
    }

    /// Draw a picture on the screen of the keyboard.
    ///
    /// The screen of the 2022/2024 platform takes the picture in one feature report
    /// (`00 65` and the 640 bytes of the picture), so nothing else on the board is
    /// touched: the lighting, the mappings and the actuation points stay as they
    /// are. The picture goes out in the byte order the board takes, column by
    /// column.
    ///
    /// [EXPERIMENTAL] the frame was measured on an Apex Pro 2024 (`0x1640`) with
    /// GG running (2026-10-26); the picture has not been seen on the board yet.
    pub fn write_screen_picture(&self, bitmap: &crate::screen::ScreenBitmap) -> Result<()> {
        let picture = bitmap.to_layout(self.screen_layout());
        let command = ScreenBitmapCommand { bitmap: &picture };

        let report_builder = HidReportBuilder::new(HidDeviceType::Keyboard);
        let mut buffer = [0u8; ScreenBitmapCommand::REPORT_SIZE];
        let size = report_builder.build_report(command, &mut buffer)?;

        self.inner
            .send_feature(&buffer[..size], ScreenBitmapCommand::REPORT_SIZE)
    }

    /// Draw a profile picture on the keyboard's screen (`opengg screen`).
    ///
    /// A "commit" used to follow it, meant as GG's `69`. It went out with a second report ID in front (`00 00 69`),
    /// so the board read the command `00`, a frame no specification defines; sent as built, `69` is
    /// `disable_gamesense_oled` (Confirmed 2026-12-08), which takes the screen back and would undo the picture. So
    /// nothing follows the picture now. [EXPERIMENTAL] Whether the board paints its status bar over this picture
    /// without the old frame is untested.
    pub fn write_screen_picture_committed(&mut self, bitmap: &crate::screen::ScreenBitmap) -> Result<()> {
        self.write_screen_picture(bitmap)
    }

    /// Draw a picture on the keyboard's screen the way GG's screener does.
    ///
    /// This is the GameSense path of GG (`gamesense_oled_display`): the frame is `00 61 <640
    /// bytes>`, the same feature report as the picture of the profile but with the command byte
    /// of the screener. The board takes the whole panel for it, without the status bar it paints
    /// over the picture of a profile.
    ///
    /// **Confirmed on hardware** on an Apex Pro 2024 (`0x1640`), 2026-11-15: one 643-byte
    /// feature report `00 61 <640 bytes>` paints the whole panel with the icon and the figures of
    /// the screener, and the board adds nothing of its own over it. `[EXPERIMENTAL]` on the other keyboards of GG's
    /// GameSense OLED family ([`crate::devices::keyboards::oled::OledFamily::GameSense`]), where the
    /// column-by-column layout is assumed from the `0x1640`.
    pub fn write_screen_picture_gamesense(&self, bitmap: &crate::screen::ScreenBitmap) -> Result<()> {
        let picture = bitmap.to_layout(self.screen_layout());
        let command = GameSenseOledDisplayCommand { bitmap: &picture };

        let report_builder = HidReportBuilder::new(HidDeviceType::Keyboard);
        let mut buffer = [0u8; GameSenseOledDisplayCommand::REPORT_SIZE];
        let size = report_builder.build_report(command, &mut buffer)?;

        self.inner
            .send_feature(&buffer[..size], GameSenseOledDisplayCommand::REPORT_SIZE)
    }

    /// Give the screen back to the keyboard, as GG's engine does when a GameSense screen ends: its
    /// `reset-zone-to-background-image` sends `disable_gamesense_oled`, `69` in an output report of 65
    /// (`base_apex_legacy.lisp`, included by `apex_pro_2024.lisp`; `schermoreset.pcapng`, 2026-12-08, GG 80,
    /// fw 4.16.8). The report goes out as built, report ID first, through the same write as the hardware-confirmed
    /// on-board commands. Until 2026-12-08 the generic `send_raw` put a second `00` in front of it, so the board read
    /// the command as `00` (why `00 69` "did nothing" before, owner tests 2026-10-26 and 2026-12-08). GG's GameSense OLED
    /// family only: the 2022/2024 TKL family resets its screen with another command (`oled_reset_direct_write`),
    /// which OpenGG does not send. Confirmed on an Apex Pro Gen 3 (`0x1640`, fw 4.16.8, Windows, 2026-12-08): the
    /// keyboard shows its own screen again.
    ///
    /// `[EXPERIMENTAL]` on the other keyboards of GG's `gamesense_oled_display` family (the same `69` in their
    /// specs, see [`crate::devices::keyboards::oled::OledFamily::GameSense`]); not run on them here.
    pub fn release_screen_picture(&mut self) -> Result<()> {
        if crate::devices::keyboards::oled::oled_family(self.inner.info().product_id)
            != Some(crate::devices::keyboards::oled::OledFamily::GameSense)
        {
            return Err(crate::Error::DeviceCommunication(
                "giving the screen back with `69` is only known for GG's GameSense OLED family".to_string(),
            ));
        }
        let report_builder = HidReportBuilder::new(HidDeviceType::Keyboard);
        let mut buffer = [0u8; KEYBOARD_REPORT_SIZE];
        let size = report_builder.build_report(ScreenCommitCommand, &mut buffer)?;
        self.inner.write_profile_packet(&buffer[..size])
    }
}

// Delegate Device trait
impl Device for ApexProTkl2023 {
    fn info(&self) -> &DeviceInfo {
        self.inner.info()
    }

    fn device_type(&self) -> DeviceType {
        self.inner.device_type()
    }

    fn initialize(&mut self) -> Result<()> {
        // The 0x4B init, where the frame needs one, is sent lazily in ensure_new_protocol_init(); the generic
        // keyboard's initialize sends nothing.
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
}

// Delegate Keyboard trait
crate::impl_keyboard_with_delegation!(ApexProTkl2023, {
    /// The on-board profile protocol of the keyboard, when it has one.
    ///
    /// The class serves the whole legacy platform (the Apex Pro, the Apex Pro TKL, the Apex Pro 2024
    /// and their siblings) beside the 2022+ family: the family decides whether the keyboard speaks the
    /// legacy profile protocol at all, and the codec of the family carries its payload layout.
    fn onboard_codec(&self) -> Option<&'static dyn crate::devices::keyboards::onboard::OnboardProfileCodec> {
        self.inner.onboard_codec()
    }

    fn begin_onboard_transaction(&self) -> Result<crate::devices::keyboards::io_gate::DeviceIoGuard<'_>> {
        self.inner.begin_onboard_transaction()
    }

    /// Read one on-board profile slot (0-based).
    async fn read_onboard_profile(&self, slot: u8) -> Result<crate::devices::keyboards::onboard::ProfileImage> {
        self.inner.read_onboard_profile(slot).await
    }

    /// Read `pulls` resource-buffer windows of one on-board profile slot (0-based), for a backup.
    async fn read_onboard_profile_region(
        &self,
        slot: u8,
        pulls: usize,
    ) -> Result<crate::devices::keyboards::onboard::ProfileImage> {
        self.inner.read_onboard_profile_region(slot, pulls).await
    }

    /// Restore one verified backup image into one slot without deploying it.
    async fn restore_onboard_profile_region(
        &self,
        slot: u8,
        region: &[u8],
    ) -> Result<crate::devices::keyboards::onboard::WriteStats> {
        self.inner.restore_onboard_profile_region(slot, region).await
    }

    async fn canary_write_onboard(
        &self,
        plan: &crate::devices::keyboards::apex_pro::gen3::editor::CanaryPlan,
    ) -> Result<crate::devices::keyboards::onboard::WriteStats> {
        self.inner.canary_write_onboard(plan).await
    }

    async fn canary_deploy_onboard(
        &self,
        proof: &crate::devices::keyboards::apex_pro::gen3::editor::DeployProof,
    ) -> Result<()> {
        self.inner.canary_deploy_onboard(proof).await
    }

    /// Write one on-board profile slot (0-based) with `payload` bytes.
    async fn write_onboard_profile(
        &self,
        slot: u8,
        payload: &[u8],
    ) -> Result<crate::devices::keyboards::onboard::WriteStats> {
        self.inner.write_onboard_profile(slot, payload).await
    }

    /// Make the keyboard run a profile slot.
    async fn load_onboard_profile(&self, slot: u8) -> Result<()> {
        self.inner.load_onboard_profile(slot).await
    }

    /// The 2022/2024 keyboards with an OLED take the picture in one frame. A model with a capability row answers by
    /// it: only the column-packed screen takes this frame (the `0x1628` writes `1F 81`, the Minis and the Apex 9
    /// have no screen).
    fn has_screen(&self) -> bool {
        let product_id = self.inner.info().product_id;
        match caps::model_caps(product_id) {
            Some(row) => matches!(row.oled, caps::OledImage::ColumnPacked),
            None => crate::devices::keyboards::oled::oled_family(product_id).is_some(),
        }
    }

    /// The picture of these keyboards goes out column by column.
    fn screen_layout(&self) -> crate::screen::BitmapLayout {
        crate::screen::BitmapLayout::for_product_id(self.inner.info().product_id)
    }

    /// Send one command byte, for the development tools.
    async fn write_raw_command(&mut self, code: u8) -> Result<()> {
        let mut buffer = [0u8; KEYBOARD_REPORT_SIZE];
        buffer[1] = code;
        // Written as it is, report ID first, through the write of the confirmed on-board commands.
        self.inner.write_profile_packet(&buffer)
    }

    async fn write_screen(&mut self, bitmap: &crate::screen::ScreenBitmap, _slot: u8) -> Result<()> {
        self.write_screen_picture_committed(bitmap)
    }

    async fn write_screen_gamesense(&mut self, bitmap: &crate::screen::ScreenBitmap) -> Result<()> {
        self.write_screen_picture_gamesense(bitmap)
    }

    async fn release_screen(&mut self) -> Result<()> {
        self.release_screen_picture()
    }

    async fn set_color(&mut self, color: Color) -> Result<()> {
        if self.uses_new_protocol() {
            return self.send_direct_rgb_new_protocol(color);
        }
        self.inner.set_color(color).await
    }

    async fn set_zone_colors(&mut self, colors: &[Color]) -> Result<()> {
        if self.uses_new_protocol() {
            // For zone colors, just use the first color for all keys via direct protocol
            let color = colors.first().copied().unwrap_or(Color::BLACK);
            return self.send_direct_rgb_new_protocol(color);
        }
        self.inner.set_zone_colors(colors).await
    }

    fn lighting_zone_count(&self) -> usize {
        if self.uses_new_protocol() {
            // The current direct-mode zone writer uses one colour for the entire board.
            1
        } else {
            self.inner.zone_count()
        }
    }

    async fn apply(&mut self) -> Result<()> {
        // Direct mode is live-streamed. The APPLY/save command (0x09) makes the
        // controller fall back to its stored profile, discarding the colours we
        // just sent, so the board visibly ignores every RGB command.
        if self.uses_new_protocol() {
            return Ok(());
        }
        self.inner.apply().await
    }

    async fn set_brightness(&mut self, brightness: u8) -> Result<()> {
        if self.uses_new_protocol() {
            return self.set_direct_brightness(brightness);
        }
        self.inner.set_brightness(brightness).await
    }

    async fn set_key_color(&mut self, key_id: KeyId, color: Color) -> Result<()> {
        self.set_key_colors(&[(key_id, color)]).await
    }

    async fn set_key_colors(&mut self, key_colors: &[(KeyId, Color)]) -> Result<()> {
        if !self.uses_new_protocol() {
            return self.inner.set_key_colors(key_colors).await;
        }
        let mapping = self.inner.get_key_mapping().ok_or_else(|| {
            crate::Error::DeviceCommunication("Per-key RGB not supported - no key mapping available".to_string())
        })?;
        let mut usages = Vec::with_capacity(key_colors.len());
        for (key_id, color) in key_colors {
            match mapping.get_key_address(*key_id) {
                Some(address) => usages.push((address.hid_code, *color)),
                None => tracing::warn!("Key {key_id:?} not found in key mapping"),
            }
        }
        self.send_direct_key_colors(&usages)
    }

    async fn set_key_color_direct(&mut self, address: KeyAddress, color: Color) -> Result<()> {
        self.set_key_colors_direct(&[(address, color)]).await
    }

    async fn set_key_colors_direct(&mut self, key_colors: &[(KeyAddress, Color)]) -> Result<()> {
        if !self.uses_new_protocol() {
            return self.inner.set_key_colors_direct(key_colors).await;
        }
        let usages: Vec<(u8, Color)> = key_colors.iter().map(|(a, c)| (a.hid_code, *c)).collect();
        self.send_direct_key_colors(&usages)
    }

    async fn set_key_region(&mut self, start_hid: u8, count: u8, color: Color) -> Result<()> {
        if !self.uses_new_protocol() {
            return self.inner.set_key_region(start_hid, count, color).await;
        }
        let usages: Vec<(u8, Color)> = (0..count).map(|i| (start_hid.wrapping_add(i), color)).collect();
        self.send_direct_key_colors(&usages)
    }

    fn read_actuation_point(&mut self) -> Result<u8> {
        self.inner.read_actuation_point()
    }

    fn set_actuation_point(&mut self, value: u8) -> Result<()> {
        self.set_actuation_point(value)
    }

    fn set_actuation_point_mm(&mut self, mm: f32) -> Result<()> {
        self.set_actuation_point_mm(mm)
    }

    fn send_analog_setting(&mut self, setting: &AnalogSetting) -> Result<Option<Vec<u8>>> {
        self.send_analog_setting(setting)
    }

    fn read_gen3_profile(&mut self, slot: u8) -> Result<Gen3ProfileRead> {
        self.read_gen3_profile(slot)
    }

    fn send_display_command(&mut self, command: Apex2022DisplayCommand<'_>) -> Result<()> {
        self.send_display_command(command)
    }

    fn gen3_device(&mut self) -> Option<&mut ApexProTkl2023> {
        Some(self)
    }
});

// Deref allows access to Device trait methods like send_raw/receive_raw
impl Deref for ApexProTkl2023 {
    type Target = GenericKeyboard;

    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl DerefMut for ApexProTkl2023 {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.inner
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direct_zone_writer_reports_one_effective_zone() {
        assert_eq!(keyboard_for(product_ids::APEX_PRO_TKL_2023).lighting_zone_count(), 1);
    }

    /// La classe che guida la famiglia Apex Pro risponde con il codec del profilo on-board.
    ///
    /// Il `0x1640` (Apex Pro 2024) e' costruito da questa classe: senza la delega del codec la
    /// tastiera non risponde al protocollo del profilo, e non si puo' ne' leggerlo ne' scriverlo.
    #[test]
    fn the_class_answers_the_codec_of_its_family() {
        let apex_pro = keyboard_for(product_ids::APEX_PRO_2024);
        assert!(apex_pro.supports_onboard_profile());
        assert!(matches!(
            apex_pro.onboard_codec().map(|codec| codec.family_name()),
            Some(name) if name == "Apex Pro"
        ));

        // La famiglia 2022+ parla l'altro protocollo: nessun profilo legacy.
        let tkl_2023 = keyboard_for(product_ids::APEX_PRO_TKL_2023);
        assert!(!tkl_2023.supports_onboard_profile());
    }

    fn keyboard_for(product_id: u16) -> ApexProTkl2023 {
        let info = DeviceInfo {
            name: std::borrow::Cow::Borrowed("Test Apex Pro TKL"),
            device_type: DeviceType::Keyboard,
            vendor_id: crate::STEELSERIES_VENDOR_ID,
            product_id,
            interface_number: 3,
            usage_page: 0xFFC0,
            usage: 0x01,
            serial_number: None,
            manufacturer: Some("SteelSeries".to_string()),
            path: "/test/device/path".to_string(),
        };
        // Tests never read or write the user's saved frames.
        let mut keyboard = ApexProTkl2023::new_wireless_raw(info);
        keyboard.sent = None;
        keyboard
    }

    #[test]
    fn last_sent_colours_round_trip_per_product_id() {
        let dir = tempfile::tempdir().unwrap();
        let store = SentFrames(dir.path().join("opengg"));
        assert!(store.colours(product_ids::APEX_PRO_2024).is_empty());
        let entries = [(0x04, Color::RED), (0x1A, Color::new(1, 2, 3))];
        store.save_colours(product_ids::APEX_PRO_2024, &entries);
        assert_eq!(store.colours(product_ids::APEX_PRO_2024), entries);
        assert!(store.colours(product_ids::APEX_PRO_TKL_2023).is_empty());
        // The file name OpenGG used before the store, so a frame saved by an earlier build is found.
        assert!(dir.path().join("opengg").join("direct-frame-1640.bin").exists());
    }

    #[test]
    fn gen3_models_use_the_direct_protocol() {
        for pid in [
            product_ids::APEX_PRO_TKL_2024,
            product_ids::APEX_PRO_TKL_WIRELESS_2024_DONGLE,
            product_ids::APEX_PRO_TKL_WIRELESS_2024,
        ] {
            assert!(
                keyboard_for(pid).uses_new_protocol(),
                "PID {pid:#06x} should use the 643-byte direct protocol"
            );
        }
    }

    #[test]
    fn packet_ids_follow_gg_specs() {
        // `op | mask`: `0x61` through a receiver, `0x21` over a wireless board's cable, `0x40` on the wired 2022s.
        for (pid, packet) in [
            (
                product_ids::APEX_PRO_TKL_WIRELESS_2024_DONGLE,
                CommandCode::Apex2023DirectWireless,
            ),
            (
                product_ids::APEX_PRO_TKL_2023_WIRELESS_2,
                CommandCode::Apex2023DirectWireless,
            ),
            (
                product_ids::APEX_PRO_MINI_WIRELESS_DONGLE,
                CommandCode::Apex2023DirectWireless,
            ),
            (product_ids::APEX_PRO_TKL_WIRELESS_2024, CommandCode::RgbControl),
            (product_ids::APEX_PRO_TKL_2023_WIRELESS, CommandCode::RgbControl),
            (product_ids::APEX_PRO_MINI_WIRELESS, CommandCode::RgbControl),
            (product_ids::APEX_PRO_TKL_2024, CommandCode::Apex2023Direct),
        ] {
            let keyboard = keyboard_for(pid);
            assert_eq!(keyboard.direct_packet_id(), Some(packet), "{pid:#06x}");
            let frame = keyboard.frame_for(&keyboard.direct_entries(|_| Color::RED)).unwrap();
            assert_eq!(frame[1], packet as u8, "{pid:#06x}");
        }
    }

    #[test]
    fn wired_2023_uses_the_gg_captured_layout() {
        // [EXPERIMENTAL] layout read from a GG USBPcap capture, not yet confirmed on hardware.
        let keyboard = keyboard_for(product_ids::APEX_PRO_TKL_2023);
        assert!(keyboard.uses_new_protocol());
        assert_eq!(keyboard.direct_packet_id(), Some(CommandCode::Apex2023Direct));
        assert_eq!(keyboard.direct_keys().len(), 84);
        assert_eq!(keyboard.direct_packet_length(), 645);
        assert!(3 + keyboard.direct_keys().len() * 4 <= WIRED_2023_PACKET_LENGTH);
    }

    #[test]
    fn wired_2023_per_key_frame_lights_only_requested_keys() {
        let keyboard = keyboard_for(product_ids::APEX_PRO_TKL_2023);
        let requested = [(0x1A, Color::RED), (0x29, Color::BLUE)]; // W, Esc
        let frame = keyboard
            .frame_for(&keyboard.direct_entries(|usage| per_key_color(&requested, &[], usage)))
            .unwrap();

        assert_eq!(frame.len(), WIRED_2023_PACKET_LENGTH);
        assert_eq!(&frame[..3], &[0x00, 0x40, 0x54]);
        for (i, entry) in frame[3..3 + WIRED_2023_KEYS.len() * 4]
            .as_chunks::<4>()
            .0
            .iter()
            .enumerate()
        {
            assert_eq!(entry[0], WIRED_2023_KEYS[i]);
            let expected = match entry[0] {
                0x1A => [255, 0, 0],
                0x29 => [0, 0, 255],
                _ => [0, 0, 0],
            };
            assert_eq!(&entry[1..], &expected, "usage {:#04x}", entry[0]);
        }
        assert!(frame[3 + WIRED_2023_KEYS.len() * 4..].iter().all(|&b| b == 0));
    }

    #[test]
    fn per_key_request_keeps_previous_colours_for_unlisted_keys() {
        let previous = parse_last_frame(&[0x1A, 1, 2, 3, 0x04, 9, 9, 9]);
        let requested = [(0x04, Color::RED)];

        assert_eq!(per_key_color(&requested, &previous, 0x04), Color::RED);
        assert_eq!(per_key_color(&requested, &previous, 0x1A), Color::new(1, 2, 3));
        assert_eq!(per_key_color(&requested, &previous, 0x05), Color::BLACK);
    }

    #[test]
    fn wired_2023_key_table_has_no_duplicates() {
        let mut seen = std::collections::HashSet::new();
        assert!(WIRED_2023_KEYS.iter().all(|k| seen.insert(*k)));
    }

    #[test]
    fn profile_slots_cover_exactly_ggs_analog_keys() {
        // `hall_thresholds.keys[].hid` from GG's stored config for this model, sorted by HID.
        let mut gg_analog_keys: Vec<u8> = (0x04..=0x39).filter(|&u| u != 0x29).collect();
        gg_analog_keys.extend([
            0x64, 0x87, 0x88, 0x89, 0x8A, 0x8B, 0xE0, 0xE1, 0xE2, 0xE3, 0xE4, 0xE5, 0xE6, 0xE7, 0xF0,
        ]);
        let mut slots = WIRED_2023_PROFILE_SLOTS.to_vec();
        slots.sort_unstable();
        assert_eq!(slots, gg_analog_keys);
    }

    #[test]
    fn profile_slots_match_captured_single_key_edits() {
        let captured = [
            (0x1E, 1),  // 1
            (0x1A, 16), // W
            (0x13, 24), // P
            (0x31, 27), // backslash
            (0x04, 29), // A
            (0x0F, 37), // L
            (0x28, 41), // Enter
            (0xE1, 42), // LShift
            (0x1D, 44), // Z
            (0x38, 53), // slash
            (0xE5, 55), // RShift
            (0xE0, 56), // LCtrl
            (0xE3, 57), // LGui
            (0xE2, 58), // LAlt
            (0x2C, 60), // Space
            (0xE6, 63), // RAlt
            (0xE7, 64), // RGui / Menu
            (0xF0, 65), // Fn
            (0xE4, 66), // RCtrl
            (0x2A, 67), // Backspace
        ];
        for (usage, slot) in captured {
            assert_eq!(profile_slot(usage), Some(slot), "usage {usage:#04x}");
        }
    }

    #[test]
    fn keys_without_analog_switches_have_no_profile_slot() {
        assert_eq!(profile_slot(0x29), None); // Esc
        assert_eq!(profile_slot(0x3A), None); // F1
        assert_eq!(profile_slot(0x4F), None); // Right arrow
    }

    #[test]
    fn original_apex_pro_uses_openrgb_gen1_frame() {
        let keyboard = keyboard_for(product_ids::APEX_PRO);
        assert_eq!(keyboard.direct_packet_id(), Some(CommandCode::ApexGen1Direct));
        let frame = keyboard.frame_for(&keyboard.direct_entries(|_| Color::RED)).unwrap();
        assert_eq!(frame.len(), APEX_2023_PACKET_LENGTH);
        assert_eq!(&frame[..7], &[0x00, 0x3A, 112, 0x04, 0xFF, 0x00, 0x00]);
    }

    #[test]
    fn brightness_scales_the_frame_without_compounding() {
        let mut keyboard = keyboard_for(product_ids::APEX_PRO_TKL_2023);
        let entries = keyboard.direct_entries(|_| Color::new(200, 100, 50));

        keyboard.brightness = 50;
        let first = keyboard.frame_for(&entries).unwrap();
        let second = keyboard.frame_for(&entries).unwrap();

        assert_eq!(&first[3..7], &[0x04, 100, 50, 25]);
        assert_eq!(first, second, "scaling must not feed back into the entries");
        assert_eq!(entries[0], (0x04, Color::new(200, 100, 50)));

        keyboard.brightness = 100;
        assert_eq!(&keyboard.frame_for(&entries).unwrap()[3..7], &[0x04, 200, 100, 50]);

        keyboard.brightness = 0;
        assert_eq!(&keyboard.frame_for(&entries).unwrap()[3..7], &[0x04, 0, 0, 0]);
    }

    #[test]
    fn gen3_takes_the_2024_tkl_table_in_645_bytes() {
        for pid in [
            product_ids::APEX_PRO_TKL_2024,
            product_ids::APEX_PRO_TKL_2024_CYBER,
            product_ids::APEX_PRO_TKL_2024_STEEL,
        ] {
            let keyboard = keyboard_for(pid);
            assert_eq!(keyboard.direct_keys(), &caps::TKL_2024_LIGHTING_KEYS[..], "{pid:#06x}");
            assert_eq!(keyboard.direct_packet_length(), 645, "{pid:#06x}");
        }
    }

    #[test]
    fn wireless_frames_are_642_bytes_over_the_layout_of_the_model() {
        for (pid, keys) in [
            (product_ids::APEX_PRO_TKL_2023_WIRELESS, WIRED_2023_KEYS),
            (product_ids::APEX_PRO_TKL_2023_WIRELESS_2, WIRED_2023_KEYS),
            (
                product_ids::APEX_PRO_TKL_WIRELESS_2024,
                &caps::TKL_2024_LIGHTING_KEYS[..],
            ),
            (
                product_ids::APEX_PRO_TKL_WIRELESS_2024_DONGLE,
                &caps::TKL_2024_LIGHTING_KEYS[..],
            ),
            (product_ids::APEX_PRO_MINI_WIRELESS, &MINI_LIGHTING_KEYS[..]),
            (product_ids::APEX_PRO_MINI_WIRELESS_DONGLE, &MINI_LIGHTING_KEYS[..]),
        ] {
            let keyboard = keyboard_for(pid);
            assert_eq!(keyboard.direct_keys(), keys, "{pid:#06x}");
            assert_eq!(keyboard.direct_packet_length(), 642, "{pid:#06x}");
        }
    }

    #[test]
    fn apex_9_tkl_uses_the_0x40_frame_in_513_bytes_without_init_before_gen3_firmware() {
        // The Apex 9 Mini takes the Mini layout instead (`mini_boards_take_the_mini_layout`).
        let pid = product_ids::APEX_9_TKL;
        let keyboard = keyboard_for(pid);
        assert_eq!(
            keyboard.direct_packet_id(),
            Some(CommandCode::Apex2023Direct),
            "{pid:#06x}"
        );
        assert_eq!(keyboard.direct_packet_length(), 513, "{pid:#06x}");
        assert!(!keyboard.needs_init(), "{pid:#06x}");
        assert_eq!(keyboard.direct_keys(), WIRED_2023_KEYS);

        let frame = keyboard.frame_for(&keyboard.direct_entries(|_| Color::RED)).unwrap();
        assert_eq!(frame.len(), 513);
        let count = u8::try_from(WIRED_2023_KEYS.len()).unwrap();
        assert_eq!(&frame[..7], &[0x00, 0x40, count, 0x04, 0xFF, 0x00, 0x00]);
        assert!(frame[3 + WIRED_2023_KEYS.len() * 4..].iter().all(|&b| b == 0));
    }

    #[test]
    fn gen1_fork_models_use_the_0x3a_frame_without_init() {
        for pid in [
            product_ids::APEX_5,
            product_ids::APEX_7_TKL,
            product_ids::APEX_PRO_TKL,
            product_ids::APEX_PRO_2024,
            product_ids::APEX_7,
            product_ids::APEX_7_2024,
        ] {
            let keyboard = keyboard_for(pid);
            assert_eq!(
                keyboard.direct_packet_id(),
                Some(CommandCode::ApexGen1Direct),
                "{pid:#06x}"
            );
            assert_eq!(keyboard.direct_packet_length(), APEX_2023_PACKET_LENGTH, "{pid:#06x}");
            assert!(!keyboard.needs_init(), "{pid:#06x}");
            assert_eq!(keyboard.direct_keys().len(), 112);
        }
    }

    #[test]
    fn no_model_sends_the_0x4b_init() {
        // GG sends no `0x4B` before a direct frame on any of these (through a receiver it is `oled_reset_direct_write`).
        for m in crate::devices::keyboards::models::KEYBOARD_MODELS {
            assert!(
                m.direct.is_none_or(|d| !d.frame(false).init && !d.frame(true).init),
                "{:#06x}",
                m.product_id
            );
        }
    }

    #[test]
    fn key_table_covers_every_led_including_the_logo() {
        assert_eq!(TKL_KEYS.len(), 112);
        assert_eq!(*TKL_KEYS.last().unwrap(), 0xFB, "logo LED must be addressed");
        // The direct packet is a 3-byte header plus 4 bytes per key.
        assert!(3 + TKL_KEYS.len() * 4 <= APEX_2023_PACKET_LENGTH);
    }
    #[test]
    fn screen_release_report_matches_gg() {
        use crate::devices::hid_reports::{HidDeviceType, HidReportBuilder, KEYBOARD_REPORT_SIZE, ScreenCommitCommand};
        // `schermoreset.pcapng`: GG's 69 is the report ID, 69, then 63 zeros. The buffer is written as it is
        // (`write_profile_packet`), so the board reads 69 as the command.
        let builder = HidReportBuilder::new(HidDeviceType::Keyboard);
        let mut out = [0xFFu8; KEYBOARD_REPORT_SIZE];
        assert_eq!(builder.build_report(ScreenCommitCommand, &mut out).unwrap(), 65);
        assert_eq!(out[..2], [0, 0x69]);
        assert!(out[2..].iter().all(|b| *b == 0));
    }

    #[test]
    fn gen3_firmware_cut_off_is_1_19_7() {
        assert!(is_gen3_firmware("1.19.7"));
        assert!(is_gen3_firmware("V1.20.0"));
        assert!(!is_gen3_firmware("1.19.6"));
        assert!(!is_gen3_firmware("garbage"));
    }

    #[test]
    fn firmware_answers_are_told_apart_by_their_shape() {
        // Gen 1 (0x1614, upstream): bare NUL-padded ASCII, legacy frame even though 4.8.1 > 1.19.7.
        let bare = parse_firmware_reply(b"4.8.1\0\0\0").expect("bare");
        assert_eq!(bare, FirmwareReply::Bare("4.8.1".into()));
        assert!(!bare.is_gen3());
        assert_eq!(parse_firmware_reply(b"\x004.8.1\0"), Some(bare));
        // Gen 2+ (0x1628): echoed, with or without the report ID.
        for reply in [&b"\x90\x001.19.7\0"[..], &b"\x00\x90\x001.19.7\0"[..]] {
            let echoed = parse_firmware_reply(reply).expect("echoed");
            assert_eq!(echoed, FirmwareReply::Echoed("1.19.7".into()));
            assert!(echoed.is_gen3());
        }
        assert_eq!(parse_firmware_reply(b"\x90\x00@err"), None);
        assert_eq!(parse_firmware_reply(&[0xFF; 8]), None);
        // A 0x90 further in is not an echo.
        assert_eq!(parse_firmware_reply(b"\x01\x02\x90\x001.19.7\0"), None);
    }

    #[test]
    fn mini_boards_take_the_mini_layout() {
        for pid in [
            product_ids::APEX_PRO_MINI,
            product_ids::APEX_PRO_MINI_2024,
            product_ids::APEX_9_MINI,
        ] {
            let keyboard = keyboard_for(pid);
            assert_eq!(keyboard.direct_keys(), MINI_LIGHTING_KEYS, "{pid:#06x}");
            assert_eq!(keyboard.direct_packet_length(), 513, "{pid:#06x}");
            assert!(!keyboard.needs_init(), "{pid:#06x}");
            assert!(3 + MINI_LIGHTING_KEYS.len() * 4 <= 513);
        }
    }

    #[test]
    fn analog_settings_are_refused_before_io_off_the_0x1628() {
        for pid in [
            product_ids::APEX_PRO_2024,
            product_ids::APEX_PRO_TKL_2024,
            product_ids::APEX_PRO_MINI,
        ] {
            let mut keyboard = keyboard_for(pid);
            let err = keyboard
                .send_analog_setting(&AnalogSetting::Actuation {
                    layer: HallLayer::Primary,
                    tenths_mm: Some(10),
                })
                .unwrap_err();
            assert!(err.to_string().contains("not supported"), "{pid:#06x}: {err}");
        }
    }

    #[test]
    fn only_the_primary_actuation_frame_counts_as_confirmed() {
        assert!(
            AnalogSetting::Actuation {
                layer: HallLayer::Primary,
                tenths_mm: Some(1)
            }
            .is_confirmed()
        );
        for setting in [
            AnalogSetting::Thresholds {
                layer: HallLayer::Primary,
                keys: Vec::new(),
            },
            AnalogSetting::Actuation {
                layer: HallLayer::Second,
                tenths_mm: Some(1),
            },
            AnalogSetting::Actuation {
                layer: HallLayer::Primary,
                tenths_mm: None,
            },
            AnalogSetting::ReleaseMode(2),
            AnalogSetting::RapidTriggerSensitivity(2),
            AnalogSetting::RapidTap(true),
            AnalogSetting::RapidTapPairs(Vec::new()),
        ] {
            assert!(!setting.is_confirmed(), "{setting:?}");
        }
    }

    #[test]
    fn actuation_frames_carry_every_analog_key_in_hid_order() {
        let (report, feature) = analog_report(&AnalogSetting::Actuation {
            layer: HallLayer::Primary,
            tenths_mm: Some(18),
        })
        .unwrap();
        assert!(feature);
        assert_eq!(report.len(), PROFILE_CHUNK_REPORT_SIZE);
        assert_eq!(&report[..5], &[0x00, 0x38, 0x61, 68, 0x00]);
        let entries = report[5..5 + 68 * 3].as_chunks::<3>().0;
        assert_eq!(entries.iter().map(|e| e[0]).collect::<Vec<_>>(), analog_keys());
        assert!(entries.iter().all(|e| e[1] == 47 && e[2] == 42));
        assert!(
            analog_report(&AnalogSetting::Actuation {
                layer: HallLayer::Primary,
                tenths_mm: Some(41)
            })
            .is_err()
        );
    }

    #[test]
    fn a_damaged_saved_frame_is_not_a_merge_base() {
        let dir = tempfile::tempdir().unwrap();
        let store = SentFrames(dir.path().join("opengg"));
        let mut frame: Vec<(u8, u8, u8)> = analog_keys().iter().map(|&hid| (hid, 47, 42)).collect();
        frame[5] = (frame[5].0, 42, 47);
        store.save_thresholds(HallLayer::Primary, &frame);
        assert!(store.thresholds(HallLayer::Primary).is_none());
        assert!(key_actuation_setting_in(Some(&store), HallLayer::Primary, &[(0x1A, 10)]).is_err());
        assert!(
            analog_report(&AnalogSetting::Thresholds {
                layer: HallLayer::Primary,
                keys: frame
            })
            .is_err()
        );
        // All zero is the second layer's "off", not a primary-layer value.
        let zero: Vec<(u8, u8, u8)> = analog_keys().iter().map(|&hid| (hid, 0, 0)).collect();
        store.save_thresholds(HallLayer::Second, &zero);
        assert!(store.thresholds(HallLayer::Second).is_some());
        store.save_thresholds(HallLayer::Primary, &zero);
        assert!(store.thresholds(HallLayer::Primary).is_none());
    }

    #[test]
    fn key_actuation_merges_onto_the_last_sent_layer_only() {
        let dir = tempfile::tempdir().unwrap();
        let store = SentFrames(dir.path().join("opengg"));
        let w = 0x1A;
        assert!(key_actuation_setting_in(Some(&store), HallLayer::Primary, &[(w, 10)]).is_err());

        let Some((layer, frame)) = hall_frame(&AnalogSetting::Actuation {
            layer: HallLayer::Primary,
            tenths_mm: Some(18),
        })
        .unwrap() else {
            panic!("a threshold frame");
        };
        store.save_thresholds(layer, &frame);
        let AnalogSetting::Thresholds { keys, .. } =
            key_actuation_setting_in(Some(&store), HallLayer::Primary, &[(w, 10)]).unwrap()
        else {
            panic!("thresholds");
        };
        assert_eq!(keys.iter().find(|k| k.0 == w), Some(&(w, 21, 18)));
        assert!(keys.iter().filter(|k| k.0 != w).all(|k| (k.1, k.2) == (47, 42)));
        // The second layer has no saved frame.
        assert!(key_actuation_setting_in(Some(&store), HallLayer::Second, &[(w, 10)]).is_err());
        // Esc has no analog switch.
        assert!(key_actuation_setting_in(Some(&store), HallLayer::Primary, &[(0x29, 10)]).is_err());
    }

    #[test]
    fn rapid_tap_pairs_need_analog_keys() {
        let pair = |hid_1, hid_2| RapidTapPair {
            hid_1,
            hid_2,
            mode: 0,
            report_both: false,
        };
        assert!(analog_report(&AnalogSetting::RapidTapPairs(vec![pair(0x04, 0x07)])).is_ok());
        assert!(analog_report(&AnalogSetting::RapidTapPairs(vec![pair(0x04, 0x29)])).is_err());
    }

    #[test]
    fn a_slot_read_asks_for_25_chunks_of_its_file() {
        let requests = gen3_read_requests(3).unwrap();
        assert_eq!(requests.len(), 25);
        assert!(requests.iter().all(|r| r.fs_id == 0x83 && r.size == 500));
        assert_eq!(requests[24].offset, 12_000);
        assert!(gen3_read_requests(5).is_err());
    }

    #[test]
    fn chunk_replies_assemble_into_the_blob_and_bad_headers_are_refused() {
        let reply = |fill: u8| {
            let mut r = vec![0x00, 0x83, 0x00];
            r.extend(std::iter::repeat_n(fill, 642));
            r
        };
        let replies: Vec<Vec<u8>> = (0..25).map(|i| reply(i as u8)).collect();
        let (headers, data) = assemble_gen3_replies(&replies).unwrap();
        assert_eq!(headers.len(), 25);
        assert_eq!(data.len(), profile::PROFILE_LEN);
        assert_eq!(data[500], 1);
        assert_eq!(data[12_499], 24);
        let mut bad = replies.clone();
        bad[3][2] = 1;
        assert!(assemble_gen3_replies(&bad).is_err());
        let mut short = replies;
        short[0].truncate(100);
        assert!(assemble_gen3_replies(&short).is_err());
    }

    #[test]
    fn the_profile_read_is_refused_before_io_without_a_caps_row() {
        let mut keyboard = keyboard_for(product_ids::APEX_PRO_2024);
        let err = keyboard.read_gen3_profile(0).unwrap_err();
        assert!(err.to_string().contains("not supported"), "{err}");
    }

    #[test]
    fn display_commands_are_refused_before_io_off_the_0x1628() {
        let picture = [0u8; 640];
        for pid in [
            product_ids::APEX_PRO_2024,
            product_ids::APEX_PRO_TKL_2024,
            product_ids::APEX_PRO_MINI,
        ] {
            let mut keyboard = keyboard_for(pid);
            let direct_write = pid == product_ids::APEX_PRO_TKL_2024;
            for command in [
                Apex2022DisplayCommand::ClearDirect,
                Apex2022DisplayCommand::Oled(&picture),
                Apex2022DisplayCommand::OledReset,
                Apex2022DisplayCommand::OnboardImage(&picture),
                Apex2022DisplayCommand::WirelessOled {
                    receiver: true,
                    image: &picture,
                },
                Apex2022DisplayCommand::WirelessOledReset { receiver: false },
            ] {
                // The 2024 TKL takes `1F 81` / `1F 82` from GG's spec: those get past the gate.
                if direct_write
                    && matches!(
                        command,
                        Apex2022DisplayCommand::Oled(_) | Apex2022DisplayCommand::OledReset
                    )
                {
                    continue;
                }
                let err = keyboard.send_display_command(command).unwrap_err().to_string();
                assert!(
                    err.contains("not supported") || err.contains("only"),
                    "{pid:#06x}: {err}"
                );
            }
        }
    }

    #[test]
    fn macro_read_covers_9600_bytes_in_16_chunks() {
        let requests = macro_read_requests();
        assert_eq!(requests.len(), 16);
        assert_eq!(requests[15].offset_events, 2250);
        let reply = |fill: u8| {
            let mut r = vec![0u8; PROFILE_CHUNK_REPORT_SIZE];
            r[1] = 0xB7;
            r[7..607].fill(fill);
            r
        };
        let replies: Vec<Vec<u8>> = (0..16).map(|i| reply(i as u8)).collect();
        let data = macro_data(&replies).unwrap();
        assert_eq!((data.len(), data[600], data[9599]), (9600, 1, 15));
        assert!(macro_data(&replies[..15]).is_err());
        let mut wrong = replies;
        wrong[3][1] = 0x83;
        assert!(macro_data(&wrong).unwrap_err().to_string().contains("macro chunk 3"));
    }

    #[test]
    fn device_query_error_bytes_are_failures() {
        assert_eq!(
            device_query_answer(&[0, 0xF5, 0, 4], DeviceQueryCommand::Region)
                .unwrap()
                .unwrap(),
            4
        );
        assert!(
            device_query_answer(&[0, 0xF5, 1, 4], DeviceQueryCommand::Region)
                .unwrap()
                .is_err()
        );
        assert!(device_query_answer(&[0, 0xF2, 0, 4], DeviceQueryCommand::Region).is_none());
    }

    #[test]
    fn device_commands_are_refused_before_io_off_the_0x1628() {
        for pid in [product_ids::APEX_PRO_2024, product_ids::APEX_PRO_TKL_2024] {
            let mut keyboard = keyboard_for(pid);
            assert!(
                keyboard
                    .meta_key(0xF0)
                    .unwrap_err()
                    .to_string()
                    .contains("not supported")
            );
            assert!(
                keyboard
                    .write_region(1)
                    .unwrap_err()
                    .to_string()
                    .contains("not supported")
            );
            assert!(
                keyboard
                    .device_region()
                    .unwrap_err()
                    .to_string()
                    .contains("not supported")
            );
            assert!(
                keyboard
                    .read_macro_data()
                    .unwrap_err()
                    .to_string()
                    .contains("not supported")
            );
            let err = keyboard.poll_firmware_version().unwrap_err();
            assert!(err.to_string().contains("not supported"), "{err}");
        }
    }
}
