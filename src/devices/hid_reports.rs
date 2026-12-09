//! Structured HID report types for SteelSeries devices.
//!
//! This module provides type-safe HID command construction and validation
//! for SteelSeries keyboards and headsets, replacing primitive byte array building.

use super::key_mapping::{KeyAddress, KeyId, KeyMapping};
use crate::rgb::Color;
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt;

/// Standard HID report size for SteelSeries keyboards (includes report ID).
pub const KEYBOARD_REPORT_SIZE: usize = 65;

/// Standard HID report size for SteelSeries headsets (no report ID).
pub const HEADSET_REPORT_SIZE: usize = 64;

/// Buffer a Modern-family mouse command is serialized into. The reports themselves are shorter and variable
/// in length (the longest, a Rival 5 logo colour, is 34 bytes), so `serialize` returns the used length.
pub const MOUSE_REPORT_BUFFER_SIZE: usize = 65;

/// Bit set on the first byte of every command sent to the 2.4 GHz receiver PID of a Modern-family mouse.
pub const MOUSE_DONGLE_FLAG: u8 = 0x40;

/// Maximum number of RGB zones supported by keyboards.
pub const MAX_RGB_ZONES: usize = 12;

/// SteelSeries HID command codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum CommandCode {
    /// Apply/Save settings (0x09)
    Apply = 0x09,
    /// RGB zone control (0x21)
    RgbControl = 0x21,
    /// Brightness control (0x22)
    Brightness = 0x22,
    /// Reactive mode (0x25)
    ReactiveMode = 0x25,
    /// Color shift (0x26)
    ColorShift = 0x26,
    /// Per-key RGB control (0x23)
    /// NOTE: This command code is a placeholder. The actual per-key RGB command
    /// for SteelSeries keyboards has not been discovered and may be different.
    PerKeyRgb = 0x23,
    /// [EXPERIMENTAL] Apex Pro TKL 2023 direct-mode lighting frame (0x40), sent as a feature
    /// report by `ApexProTkl2023`. See docs/reconstructed/captures/apex-pro-tkl-2023.md.
    Apex2023Direct = 0x40,
    /// [EXPERIMENTAL] Direct-mode lighting frame of the wireless Apex Pro TKL models (0x61), see
    /// [`DirectFrameCommand`]. Not listed as confirmed in `docs/opengg/reference/protocol-status.md`.
    Apex2023DirectWireless = 0x61,
    /// [EXPERIMENTAL] Direct-mode lighting frame of the original Apex Pro (0x3A), from OpenRGB, untested.
    ApexGen1Direct = 0x3A,
    /// [EXPERIMENTAL] Apex M750 direct frame, from a community fork, untested. The frame has no command byte
    /// at offset 1; `0x8E` is byte 4 of its header `00 00 00 01 8E 01 03 06 16`. See [`ApexMDirectCommand`].
    ApexMDirect = 0x8E,
    /// [EXPERIMENTAL] Apex M750 enable sequence, from a community fork, untested. The three reports have no
    /// shared leading byte: `0x01` is byte 4 of the first and third, the second carries `03` there (owned
    /// by [`CommandCode::ProfileChunk`]). See [`ApexMEnableCommand`].
    ApexMEnable = 0x01,
    /// [EXPERIMENTAL] Gen 3 init feature report (0x4B) sent once before the first direct frame, see
    /// [`DirectInitCommand`].
    Apex2023Init = 0x4B,
    /// Actuation point control (0x2D) - EXPERIMENTAL
    /// NOTE: This command code is experimental based on hardware research.
    ActuationControl = 0x2D,
    /// [EXPERIMENTAL] Apex Pro 2024 primary threshold table; GG trace 2026-10-29, PID 0x1640.
    /// This is not an onboard-profile upload and has not been replay-verified from OpenGG.
    Apex2024Thresholds = 0x31,
    /// [EXPERIMENTAL] Select volatile profile state (GG's `set_profile_volatile`).
    ApexProfileVolatile = 0x41,
    /// [EXPERIMENTAL] Apex Pro TKL 2023 on-board profile chunk (0x03, header `03 01 80`), see
    /// `ProfileChunkCommand`. The legacy Apex family uses the same command code with a different header
    /// (`03 00 | buffer offset u16 | size u16 | payload`), confirmed on hardware on an Apex 7, see
    /// [`OnboardBufferWriteCommand`].
    ProfileChunk = 0x03,
    /// Legacy Apex (Apex 7, Apex Raw, Apex 2014) resource-buffer pull (0x85), see
    /// `OnboardPayloadPullCommand`: answered by the keyboard's ordinary input report, not by a pull-specific
    /// one. Confirmed on hardware on an Apex 7 (`0x1612`).
    OnboardPayloadPull = 0x85,
    /// Legacy Apex resource-buffer push into a profile file (0x05), see [`OnboardPayloadPushCommand`]:
    /// the write side of the transfer, answered by the interrupt report `05 01 …`. Confirmed on hardware on
    /// an Apex 7 (`0x1612`).
    OnboardPayloadPush = 0x05,
    /// Legacy Apex on-board file open (0x88), see [`OnboardFileOpenCommand`]: the frame the
    /// write API sends before it pushes a file, answered by the interrupt report `88 01 …`. Confirmed on
    /// hardware on an Apex 7 (`0x1612`).
    OnboardFileOpen = 0x88,
    /// Legacy Apex profile commit (0xEB), see [`OnboardFileCommitCommand`]: the frame the write
    /// API sends after the last push of the profile region. Confirmed on hardware on an Apex 7 (`0x1612`).
    OnboardFileCommit = 0xEB,
    /// Legacy Apex on-board payload read (0x83), see `OnboardBufferReadCommand`. Confirmed on hardware on an
    /// Apex 7 (`0x1612`).
    OnboardBufferRead = 0x83,
    /// Legacy Apex firmware-version poll (0x90): `90 <source>`, answered on the interrupt
    /// endpoint with the ASCII firmware version. The source byte selects which firmware answers -
    /// [`FirmwareSource::Keyboard`] (`90 00`) the keyboard's, [`FirmwareSource::Led`] (`90 01`) the LED
    /// controller's. See [`OnboardFirmwareVersionCommand`]. Confirmed on hardware on an Apex 7 (`0x1612`).
    OnboardFirmwareVersion = 0x90,
    /// Legacy Apex layout query (0xF4), see [`OnboardLayoutQueryCommand`]: `f4`, answered on the interrupt
    /// endpoint with `<layout id> <region id>`. Read-only. GG sends it when it opens an Apex Pro 2024
    /// (`apex-identificazione.pcapng`, answered `01 03`); its writing twin `74 <layout> <region>` is never sent
    /// by opengg.
    OnboardLayoutQuery = 0xF4,
    /// `[EXPERIMENTAL]` Legacy Apex driver mode (0x6C): GG's engine writes `6c 00 01` when it opens a
    /// device (`DriverModeEnable` in its init-sequence descriptor, the fourth frame of its opening
    /// chain, in the read capture and answered by nothing) and `6c 00 00` at session close (engine-side
    /// only). Same report number 0, same command, one byte apart. **Nothing in opengg sends it.** See
    /// [`OnboardDriverModeCommand`]. GG's chain also carries `f4 00`, answered `1`, whose meaning is
    /// unknown and which `opengg` does not implement at all.
    OnboardDriverMode = 0x6C,
    /// Legacy Apex profile deploy (0x89): GG's `89 <1-based profile id>`, the
    /// `load_profile` frame seen behind profile-file transfers in the reference capture (slots 0, 1, 2, 4
    /// going out as 1, 2, 3, 5). **This writes to the device** - the keyboard runs the slot named, which is
    /// what a deployed slot answers with: confirmed on hardware on an Apex 7 (`0x1612`). The
    /// `opengg onboard write` and `opengg onboard load` commands send it, on request only; a plain read sends
    /// nothing. See [`OnboardProfileDeployCommand`].
    OnboardProfileDeploy = 0x89,
    /// [EXPERIMENTAL] Screen picture of the keyboards with an OLED (0x65): a feature report that
    /// carries the 640 bytes of the picture behind the command byte. Measured on an Apex Pro 2024
    /// (`0x1640`) with GG running: the frame is `00 65 <640 bytes> 00` and the picture is the one
    /// GG keeps in `devices.settings.oled_display.data`, byte for byte.
    ScreenBitmap = 0x65,
    /// GG's `disable_gamesense_oled` (0x69): an output report with the command byte and nothing else. It ends the
    /// GameSense screen and the board shows its own picture again. Confirmed on an Apex Pro Gen 3 (`0x1640`,
    /// fw 4.16.8, Windows, 2026-12-08), sent alone as built. GG also sends it behind the picture of a configuration
    /// deploy (captured on an Apex Pro 2024, 2026-10-26).
    ScreenCommit = 0x69,
    /// [EXPERIMENTAL] GG's `restart_graphics` (0x6A): an output report with the command byte and nothing else.
    /// GG sends it in front of the config's picture (`00 65`) when it applies a config to an Apex Pro 2024
    /// (`schermoreset.pcapng`, 2026-12-08). Defined, not sent. See [`RestartGraphicsCommand`].
    RestartGraphics = 0x6A,
    /// [EXPERIMENTAL] Arctis Nova 7 family sidetone level (0x39, `00 39 <0..=3>`), see
    /// [`HeadsetSettingCommand`]. From community forks, untested on hardware.
    HeadsetSidetone = 0x39,
    /// [EXPERIMENTAL] Arctis Nova 7 family microphone volume (0x37, `00 37 <0..=7>`), see
    /// [`HeadsetSettingCommand`]. From community forks, untested on hardware.
    HeadsetMicVolume = 0x37,
    /// [EXPERIMENTAL] Arctis Nova 7 family inactivity auto-off in minutes (0xA3, `00 a3 <minutes>`), see
    /// [`HeadsetSettingCommand`]. From community forks, untested on hardware.
    HeadsetAutoOff = 0xA3,
    /// [EXPERIMENTAL] Arctis Nova 7 family status query (0xB0, `00 b0`), answered by an input report that
    /// starts with `b0`, see [`HeadsetStatusQueryCommand`]. From community forks, untested on hardware.
    HeadsetStatus = 0xB0,
    /// [EXPERIMENTAL] Nova Pro Wireless battery query (`06 b7`), see [`HeadsetBatteryQueryCommand`]. GG spec
    /// `base_arctis_nova_pro_wireless`, via upstream; read upstream on a Nova Pro Wireless `0x12E0` (2026-11-21).
    HeadsetProBattery = 0xB7,
    /// [EXPERIMENTAL] Modern-family mouse polling-rate read-back (0xAB, `00 ab` zero padded), see [`MousePollRateQueryCommand`].
    /// From Mousework's read-only probe. Tested upstream on `0x1870` (wired Rival 3 Gen 2, contributor, Linux, 2026-11-17)
    /// for levels 1 and 4 (1000, 125 Hz); [EXPERIMENTAL] for levels 2 and 3 and on every other PID.
    MousePollRateQuery = 0xAB,
    /// [EXPERIMENTAL] Modern-family mouse DPI stages, see [`MouseDpiStagesCommand`]. A tag, never a wire byte: the wire opcode is
    /// the model's DPI opcode (0x34 on the Rival 3 Gen 2, the only model it is built for), a byte no
    /// `CommandCode` names here. From rivalcfg. Tested upstream on `0x1870` (contributor, Linux, 2026-11-17/18)
    /// for 2 stages with the first active and 4 with the second active (the four survived a replug); [EXPERIMENTAL] for
    /// other counts and active stages.
    MouseDpiStages = 0xFE,
    /// [EXPERIMENTAL] Rival 600 DPI preset, see [`Rival600DpiCommand`]. A tag, never a wire byte: the wire opcode 0x03 belongs to
    /// [`CommandCode::ProfileChunk`] (legacy [`OnboardBufferWriteCommand`]). From rivalcfg's `rival600` profile. Preset
    /// 1 tested upstream on `0x1724` (Linux, 2026-11-25/27; without `--preset` the value applies to preset 1 only, by the DPI
    /// button, 2026-12-04), preset 2 on `0x1724` (Linux, 2026-12-04, upstream owner's feel); [EXPERIMENTAL] on `0x172E`.
    Rival600Dpi = 0xF9,
    /// [EXPERIMENTAL] Rival 600 polling rate, see [`Rival600PollRateCommand`]. A tag, never a wire byte (wire opcode 0x04). From
    /// rivalcfg's `rival600` profile. Tested upstream on `0x1724` for all four rates (Linux, 2026-11-25/27); [EXPERIMENTAL]
    /// on `0x172E`.
    Rival600PollRate = 0xF1,
    /// [EXPERIMENTAL] Rival 600 LED colour, see [`Rival600ColorCommand`]. A tag, never a wire byte: the wire opcode 0x05 belongs
    /// to [`CommandCode::OnboardPayloadPush`]. From rivalcfg's `rival600` profile. Tested upstream on `0x1724` for all
    /// eight LEDs and for each LED alone (Linux, 2026-11-25 to 12-04); [EXPERIMENTAL] on `0x172E`.
    Rival600Color = 0xF8,
    /// [EXPERIMENTAL] Rival 600 save to on-board memory, see [`Rival600SaveCommand`]. A tag, never a wire byte: the wire opcode 0x09
    /// belongs to [`CommandCode::Apply`]. From rivalcfg's `rival600` profile (`save_command`). Tested upstream on `0x1724`
    /// (Linux, 2026-12-04); [EXPERIMENTAL] on `0x172E`.
    Rival600Save = 0xFD,
    /// [EXPERIMENTAL] Modern-family mouse polling rate (0x2B, `00 2b <code>`; 0x6B on a 2.4 GHz receiver PID),
    /// see [`MousePollRateCommand`]. From a community rivalcfg-derived fork; tested upstream on `0x1870`, not here.
    MousePollRate = 0x2B,
    /// [EXPERIMENTAL] Modern-family mouse battery query (0x92, `00 92`; 0xD2 on a 2.4 GHz receiver PID), see
    /// [`MouseBatteryQueryCommand`]. From a community rivalcfg-derived fork, untested on hardware.
    MouseBattery = 0x92,
    /// [EXPERIMENTAL] Modern-family mouse DPI, see [`MouseDpiCommand`]. A tag, never a wire byte: the wire opcode
    /// is 0x2D on every model but the Rival 3 Gen 2 (0x34), and 0x2D already belongs to
    /// [`CommandCode::ActuationControl`]. From a community rivalcfg-derived fork; tested upstream on `0x1870`, not here.
    MouseDpi = 0xF2,
    /// [EXPERIMENTAL] Modern-family mouse LED colour, see [`MouseColorCommand`]. A tag, never a wire byte: the
    /// wire opcode is 0x21 (0x61 on a 2.4 GHz receiver PID), which belong to
    /// [`CommandCode::RgbControl`] and [`CommandCode::Apex2023DirectWireless`]. From a community
    /// rivalcfg-derived fork; tested upstream on `0x1870`, not here.
    MouseColor = 0xF3,
    /// [EXPERIMENTAL] Apex 3 (`0x161A`) lighting, see [`Apex3Command`]. A tag, never a wire byte: the frames use
    /// `0x0B` (colours) and `0x0A` (brightness). From GG's decrypted device spec, via upstream; never sent on
    /// hardware.
    Apex3Lighting = 0xF5,
    /// [EXPERIMENTAL] Live analog-key settings of the 2022-firmware Apex boards (`00 38 <sub>`), see
    /// [`AnalogKeyCommand`]. From GG's decrypted device spec, via upstream. Only a `38 61` layer-0 frame with one
    /// distance (0.1 mm) on every key was sent on hardware (upstream, `0x1628`, Windows, 2026-10-25); everything else
    /// is untested.
    AnalogKeys = 0x38,
    /// [EXPERIMENTAL] 2022-firmware on-board profile read, see [`Gen3ProfileReadCommand`]. A tag, never a wire byte: the wire header
    /// is `83 01`, and 0x83 already belongs to [`CommandCode::OnboardBufferRead`] (legacy header `83 00`). Upstream
    /// tags it `0xF4`, which is [`CommandCode::OnboardLayoutQuery`] here. Tested upstream on `0x1628` (fw 1.19.7,
    /// 2026-11-10), not here.
    Gen3ProfileRead = 0xF6,
    /// [EXPERIMENTAL] Leave direct-mode lighting on the 2022-firmware boards (GG `clear_direct_write`, `00 41` in an
    /// output report), see [`Apex2022DisplayCommand::ClearDirect`]. A tag, never a wire byte: wire `0x41` belongs to
    /// [`CommandCode::ApexProfileVolatile`] (`41 01` on `0x1640`). Tested upstream on `0x1628` (2026-11-10).
    Apex2023DirectClear = 0xF7,
    /// [EXPERIMENTAL] OLED of the 2022-firmware boards (`00 1F 81 <640 bytes>` direct write, `00 1F 82` reset), see
    /// [`Apex2022DisplayCommand`]. Tested upstream on `0x1628` (2026-11-10).
    Apex2023Oled = 0x1F,
    /// [EXPERIMENTAL] SteelSeries (meta) key assignment of the 2022-firmware boards (`00 35 <hid>`), see
    /// [`MetaToggleCommand`]. From GG's device spec via upstream; never sent on hardware.
    MetaToggle = 0x35,
    /// [EXPERIMENTAL] Region write of the 2022-firmware boards (`00 75 <region>`), see [`RegionWriteCommand`].
    /// **Writes flash.** From GG's device spec via upstream; never sent on hardware.
    RegionWrite = 0x75,
    /// [EXPERIMENTAL] On-board macro data read, see [`MacroReadCommand`]. A tag, never a wire byte: the wire opcode
    /// is `0xB7`, which belongs to [`CommandCode::HeadsetProBattery`]. Tested upstream on `0x1628` (fw 1.19.7, 2026-11-11), not here.
    MacroRead = 0xFA,
    /// [EXPERIMENTAL] Physical layout query, see [`DeviceQueryCommand::Layout`]. A tag, never a wire byte: the wire
    /// opcode `0xF2` is the tag of [`CommandCode::MouseDpi`]. Tested upstream on `0x1628` (2026-11-11), not here.
    DeviceLayout = 0xFB,
    /// [EXPERIMENTAL] Region query, see [`DeviceQueryCommand::Region`]. A tag, never a wire byte: the wire opcode
    /// `0xF5` is the tag of [`CommandCode::Apex3Lighting`]. Tested upstream on `0x1628` (2026-11-11), not here.
    DeviceRegion = 0xFC,
    /// [EXPERIMENTAL] Live key-binding write of the legacy Apex family (0x63), a feature report:
    /// `00 63 <layer> <count> [hid fn k0 k1 k2 k3] x count`.
    ///
    /// GG's own device specification for the family (`base_apex_legacy`,
    /// `part1_write_button_mappings`) sends the table in two frames: the first 95 entries, the rest in a
    /// second one. The read counterpart is [`CommandCode::LiveMappingsRead`]. Not tested on hardware.
    LiveMappingsWrite = 0x63,
    /// [EXPERIMENTAL] Live key-binding read of the legacy Apex family (0xE3), a feature report:
    /// `00 E3 <layer> <count> [hid 00 00 00 00] x count`.
    ///
    /// GG's own device specification for the family (`base_apex_legacy`,
    /// `part1_read_button_mappings`) splits it the same way the write does. Not tested on hardware.
    LiveMappingsRead = 0xE3,
    /// [EXPERIMENTAL] Live key-binding write of the 2022+ family (0x36), a feature report:
    /// `00 36 <layer> <count> [hid fn k0 k1 k2 k3] x count`.
    ///
    /// GG's own device specification for the family (`base_apex_2022_wired`, `write-button-mappings`) fills
    /// the feature report, leaving five bytes for the report ID, the command byte, the layer byte and the
    /// count byte. The read counterpart is [`CommandCode::LiveMappingsRead2022`]. Not tested on hardware.
    LiveMappingsWrite2022 = 0x36,
    /// [EXPERIMENTAL] Live key-binding read of the 2022+ family (0xB6), a feature report:
    /// `00 B6 <layer> <count> [hid 00 00 00 00] x count`.
    ///
    /// GG's own device specification for the family (`base_apex_2022_wired`, `read_button_mappings`).
    /// Not tested on hardware.
    LiveMappingsRead2022 = 0xB6,
    /// [EXPERIMENTAL] The bitmap of the keys the META layer binds, legacy family (0x4D), an output report:
    /// `00 4D <32 bytes>`, one bit per HID code.
    ///
    /// GG writes it after the mapping frames of a layer (`base_apex_legacy`). Not tested on hardware.
    MetaMask = 0x4D,
    /// [EXPERIMENTAL] The META bitmap, 2022+ family (0x3C), an output report:
    /// `00 3C <32 bytes>`, one bit per HID code.
    ///
    /// GG writes it after the mapping frames of a layer (`base_apex_2022_wired`). Not tested on hardware.
    MetaMask2022 = 0x3C,
    /// [EXPERIMENTAL] Erase an on-board profile slot of the 2022+ family (0x02), an output report:
    /// `00 02 01 <file>`.
    ///
    /// GG erases the slot before it writes the chunks of the profile into it (`base_apex_2022_wired`).
    /// Not tested on hardware.
    ProfileErase = 0x02,
    /// [EXPERIMENTAL] Validate an on-board profile of the 2022+ family (0xB1), an output report:
    /// `00 B1 <slot>`.
    ///
    /// GG validates the profile after it wrote the chunks and before it deploys it
    /// (`base_apex_2022_wired`). Not tested on hardware.
    ProfileValidate = 0xB1,
    /// [EXPERIMENTAL] Deploy an on-board profile slot of the 2022+ family (0xB2), an output report:
    /// `00 B2 <slot>`.
    ///
    /// The frame that makes the keyboard run the slot (`base_apex_2022_wired`, `load_profile`). Not tested
    /// on hardware.
    ProfileDeploy = 0xB2,
}

impl fmt::Display for CommandCode {
    /// The `_EXPERIMENTAL` suffix marks a code whose protocol is not confirmed on hardware
    /// (`docs/opengg/reference/protocol-status.md`); confirmed codes carry the bare label.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CommandCode::Apply => write!(f, "APPLY"),
            CommandCode::RgbControl => write!(f, "RGB_CTRL"),
            CommandCode::Brightness => write!(f, "BRIGHTNESS"),
            CommandCode::ReactiveMode => write!(f, "REACTIVE"),
            CommandCode::ColorShift => write!(f, "COLOR_SHIFT"),
            CommandCode::PerKeyRgb => write!(f, "PERKEY_RGB_EXPERIMENTAL"),
            CommandCode::Apex2023Direct => write!(f, "APEX2023_DIRECT_EXPERIMENTAL"),
            CommandCode::Apex2023DirectWireless => write!(f, "APEX2023_DIRECT_WIRELESS_EXPERIMENTAL"),
            CommandCode::ApexGen1Direct => write!(f, "APEX_GEN1_DIRECT_EXPERIMENTAL"),
            CommandCode::Apex2024Thresholds => write!(f, "APEX2024_THRESHOLDS_EXPERIMENTAL"),
            CommandCode::ApexProfileVolatile => write!(f, "APEX_PROFILE_VOLATILE_EXPERIMENTAL"),
            CommandCode::ApexMDirect => write!(f, "APEX_M_DIRECT_EXPERIMENTAL"),
            CommandCode::ApexMEnable => write!(f, "APEX_M_ENABLE_EXPERIMENTAL"),
            CommandCode::Apex2023Init => write!(f, "APEX2023_INIT_EXPERIMENTAL"),
            CommandCode::ScreenBitmap => write!(f, "SCREEN_BITMAP_EXPERIMENTAL"),
            CommandCode::ScreenCommit => write!(f, "SCREEN_COMMIT"),
            CommandCode::RestartGraphics => write!(f, "RESTART_GRAPHICS_EXPERIMENTAL"),
            CommandCode::ActuationControl => write!(f, "ACTUATION_CTRL_EXPERIMENTAL"),
            CommandCode::ProfileChunk => write!(f, "PROFILE_CHUNK_EXPERIMENTAL"),
            CommandCode::OnboardPayloadPull => write!(f, "ONBOARD_PULL"),
            CommandCode::OnboardPayloadPush => write!(f, "ONBOARD_PUSH"),
            CommandCode::OnboardFileOpen => write!(f, "ONBOARD_FILE_OPEN"),
            CommandCode::OnboardFileCommit => write!(f, "ONBOARD_COMMIT"),
            CommandCode::OnboardBufferRead => write!(f, "ONBOARD_PAYLOAD_READ"),
            CommandCode::OnboardFirmwareVersion => write!(f, "FIRMWARE_VERSION"),
            CommandCode::OnboardLayoutQuery => write!(f, "LAYOUT_QUERY"),
            CommandCode::OnboardDriverMode => write!(f, "DRIVER_MODE_EXPERIMENTAL"),
            CommandCode::OnboardProfileDeploy => write!(f, "LOAD_PROFILE"),
            CommandCode::HeadsetSidetone => write!(f, "HEADSET_SIDETONE_EXPERIMENTAL"),
            CommandCode::HeadsetMicVolume => write!(f, "HEADSET_MIC_VOLUME_EXPERIMENTAL"),
            CommandCode::HeadsetAutoOff => write!(f, "HEADSET_AUTO_OFF_EXPERIMENTAL"),
            CommandCode::HeadsetStatus => write!(f, "HEADSET_STATUS_EXPERIMENTAL"),
            CommandCode::HeadsetProBattery => write!(f, "HEADSET_PRO_BATTERY_EXPERIMENTAL"),
            CommandCode::MousePollRateQuery => write!(f, "MOUSE_POLL_RATE_QUERY_EXPERIMENTAL"),
            CommandCode::MouseDpiStages => write!(f, "MOUSE_DPI_STAGES_EXPERIMENTAL"),
            CommandCode::Rival600Dpi => write!(f, "RIVAL600_DPI_EXPERIMENTAL"),
            CommandCode::Rival600PollRate => write!(f, "RIVAL600_POLL_RATE_EXPERIMENTAL"),
            CommandCode::Rival600Color => write!(f, "RIVAL600_COLOR_EXPERIMENTAL"),
            CommandCode::Rival600Save => write!(f, "RIVAL600_SAVE_EXPERIMENTAL"),
            CommandCode::MousePollRate => write!(f, "MOUSE_POLL_RATE_EXPERIMENTAL"),
            CommandCode::MouseBattery => write!(f, "MOUSE_BATTERY_EXPERIMENTAL"),
            CommandCode::MouseDpi => write!(f, "MOUSE_DPI_EXPERIMENTAL"),
            CommandCode::MouseColor => write!(f, "MOUSE_COLOR_EXPERIMENTAL"),
            CommandCode::Apex3Lighting => write!(f, "APEX_3_LIGHTING_EXPERIMENTAL"),
            CommandCode::AnalogKeys => write!(f, "ANALOG_KEYS_EXPERIMENTAL"),
            CommandCode::Gen3ProfileRead => write!(f, "GEN3_PROFILE_READ_EXPERIMENTAL"),
            CommandCode::Apex2023DirectClear => write!(f, "APEX2023_DIRECT_CLEAR_EXPERIMENTAL"),
            CommandCode::Apex2023Oled => write!(f, "APEX2023_OLED_EXPERIMENTAL"),
            CommandCode::MetaToggle => write!(f, "META_TOGGLE_EXPERIMENTAL"),
            CommandCode::RegionWrite => write!(f, "REGION_WRITE_EXPERIMENTAL"),
            CommandCode::MacroRead => write!(f, "MACRO_READ_EXPERIMENTAL"),
            CommandCode::DeviceLayout => write!(f, "DEVICE_LAYOUT_EXPERIMENTAL"),
            CommandCode::DeviceRegion => write!(f, "DEVICE_REGION_EXPERIMENTAL"),
            CommandCode::LiveMappingsWrite => write!(f, "LIVE_MAPPINGS_WRITE_EXPERIMENTAL"),
            CommandCode::LiveMappingsRead => write!(f, "LIVE_MAPPINGS_READ_EXPERIMENTAL"),
            CommandCode::LiveMappingsWrite2022 => write!(f, "LIVE_MAPPINGS_WRITE_2022_EXPERIMENTAL"),
            CommandCode::LiveMappingsRead2022 => write!(f, "LIVE_MAPPINGS_READ_2022_EXPERIMENTAL"),
            CommandCode::MetaMask => write!(f, "META_MASK_EXPERIMENTAL"),
            CommandCode::MetaMask2022 => write!(f, "META_MASK_2022_EXPERIMENTAL"),
            CommandCode::ProfileErase => write!(f, "PROFILE_ERASE_EXPERIMENTAL"),
            CommandCode::ProfileValidate => write!(f, "PROFILE_VALIDATE_EXPERIMENTAL"),
            CommandCode::ProfileDeploy => write!(f, "PROFILE_DEPLOY_EXPERIMENTAL"),
        }
    }
}

impl CommandCode {
    /// Parse a command byte found in a HID report.
    ///
    /// This keeps report-byte handling in one place, including compatibility
    /// with legacy captures that have used `0x2A` for placeholder per-key RGB.
    pub const fn from_report_byte(value: u8) -> Option<Self> {
        match value {
            0x09 => Some(CommandCode::Apply),
            0x21 => Some(CommandCode::RgbControl),
            0x22 => Some(CommandCode::Brightness),
            0x25 => Some(CommandCode::ReactiveMode),
            0x26 => Some(CommandCode::ColorShift),
            0x23 | 0x2A => Some(CommandCode::PerKeyRgb),
            0x40 => Some(CommandCode::Apex2023Direct),
            0x61 => Some(CommandCode::Apex2023DirectWireless),
            0x3A => Some(CommandCode::ApexGen1Direct),
            0x31 => Some(CommandCode::Apex2024Thresholds),
            0x41 => Some(CommandCode::ApexProfileVolatile),
            0xB7 => Some(CommandCode::HeadsetProBattery),
            0xAB => Some(CommandCode::MousePollRateQuery),
            0x1F => Some(CommandCode::Apex2023Oled),
            0x35 => Some(CommandCode::MetaToggle),
            0x75 => Some(CommandCode::RegionWrite),
            0x4B => Some(CommandCode::Apex2023Init),
            0x38 => Some(CommandCode::AnalogKeys),
            0x2D => Some(CommandCode::ActuationControl),
            0x03 => Some(CommandCode::ProfileChunk),
            0x85 => Some(CommandCode::OnboardPayloadPull),
            0x05 => Some(CommandCode::OnboardPayloadPush),
            0x88 => Some(CommandCode::OnboardFileOpen),
            0xEB => Some(CommandCode::OnboardFileCommit),
            0x83 => Some(CommandCode::OnboardBufferRead),
            0x90 => Some(CommandCode::OnboardFirmwareVersion),
            0xF4 => Some(CommandCode::OnboardLayoutQuery),
            0x6C => Some(CommandCode::OnboardDriverMode),
            0x89 => Some(CommandCode::OnboardProfileDeploy),
            0x39 => Some(CommandCode::HeadsetSidetone),
            0x37 => Some(CommandCode::HeadsetMicVolume),
            0xA3 => Some(CommandCode::HeadsetAutoOff),
            0xB0 => Some(CommandCode::HeadsetStatus),
            0x2B => Some(CommandCode::MousePollRate),
            0x92 => Some(CommandCode::MouseBattery),
            0x63 => Some(CommandCode::LiveMappingsWrite),
            0xE3 => Some(CommandCode::LiveMappingsRead),
            0x36 => Some(CommandCode::LiveMappingsWrite2022),
            0xB6 => Some(CommandCode::LiveMappingsRead2022),
            0x4D => Some(CommandCode::MetaMask),
            0x3C => Some(CommandCode::MetaMask2022),
            0x02 => Some(CommandCode::ProfileErase),
            0xB1 => Some(CommandCode::ProfileValidate),
            0xB2 => Some(CommandCode::ProfileDeploy),
            0x65 => Some(CommandCode::ScreenBitmap),
            0x69 => Some(CommandCode::ScreenCommit),
            0x6A => Some(CommandCode::RestartGraphics),
            _ => None,
        }
    }
}

/// Device type for HID report sizing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HidDeviceType {
    /// Keyboard (65-byte reports with report ID)
    Keyboard,
    /// Headset (64-byte reports without report ID)
    Headset,
    /// Mouse (variable-length reports that start with the report ID, at most [`MOUSE_REPORT_BUFFER_SIZE`])
    Mouse,
}

impl HidDeviceType {
    /// Get the report size for this device type.
    pub fn report_size(self) -> usize {
        match self {
            HidDeviceType::Keyboard => KEYBOARD_REPORT_SIZE,
            HidDeviceType::Headset => HEADSET_REPORT_SIZE,
            HidDeviceType::Mouse => MOUSE_REPORT_BUFFER_SIZE,
        }
    }

    /// Whether this device type includes a report ID byte.
    pub fn includes_report_id(self) -> bool {
        matches!(self, HidDeviceType::Keyboard | HidDeviceType::Mouse)
    }
}

/// A structured HID command that can be serialized to bytes.
pub trait HidCommand {
    /// Get the command code for this command.
    fn command_code(&self) -> CommandCode;

    /// Serialize the command to a byte buffer.
    /// Returns the number of bytes written.
    fn serialize(&self, buffer: &mut [u8], device_type: HidDeviceType) -> Result<usize>;

    /// Validate the command parameters.
    fn validate(&self) -> Result<()>;

    /// Get a human-readable description of the command.
    fn description(&self) -> String;
}

/// RGB zone control command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RgbZoneCommand<'a> {
    /// Zone colors (up to MAX_RGB_ZONES)
    pub colors: Cow<'a, [Color]>,
    /// Zone selector (0xFF for all zones)
    pub zone_selector: u8,
}

impl<'a> RgbZoneCommand<'a> {
    /// Create a new RGB zone command for all zones.
    pub fn new_all_zones(colors: &'a [Color]) -> Self {
        Self {
            colors: Cow::Borrowed(colors),
            zone_selector: 0xFF,
        }
    }

    /// Create a new RGB zone command with a single color for all zones.
    pub fn new_single_color(color: Color, zone_count: usize) -> Self {
        Self {
            colors: Cow::Owned(vec![color; zone_count]),
            zone_selector: 0xFF,
        }
    }

    /// Create a new RGB zone command for a specific zone.
    pub fn new_specific_zone(zone_index: u8, color: Color) -> Self {
        let mut colors = vec![Color::BLACK; MAX_RGB_ZONES];
        if zone_index < MAX_RGB_ZONES as u8 {
            colors[zone_index as usize] = color;
        }

        Self {
            colors: Cow::Owned(colors),
            zone_selector: zone_index,
        }
    }
}

impl<'a> HidCommand for RgbZoneCommand<'a> {
    fn command_code(&self) -> CommandCode {
        CommandCode::RgbControl
    }

    fn serialize(&self, buffer: &mut [u8], device_type: HidDeviceType) -> Result<usize> {
        self.validate()?;

        let report_size = device_type.report_size();
        if buffer.len() < report_size {
            return Err(Error::DeviceCommunication(format!(
                "Buffer too small: {} bytes (expected {})",
                buffer.len(),
                report_size
            )));
        }

        buffer[..report_size].fill(0);

        let mut offset = 0;

        if device_type.includes_report_id() {
            buffer[0] = 0x00;
            offset = 1;
        }

        buffer[offset] = self.command_code() as u8;
        offset += 1;

        buffer[offset] = self.zone_selector;
        offset += 1;

        for color in self.colors.iter() {
            if offset + 2 >= report_size {
                break;
            }
            buffer[offset] = color.r;
            buffer[offset + 1] = color.g;
            buffer[offset + 2] = color.b;
            offset += 3;
        }

        Ok(report_size)
    }

    fn validate(&self) -> Result<()> {
        if self.colors.is_empty() {
            return Err(Error::DeviceCommunication(
                "RGB command must have at least one color".to_string(),
            ));
        }

        if self.colors.len() > MAX_RGB_ZONES {
            return Err(Error::DeviceCommunication(format!(
                "Too many RGB zones: {} (max {})",
                self.colors.len(),
                MAX_RGB_ZONES
            )));
        }

        Ok(())
    }

    fn description(&self) -> String {
        if self.zone_selector == 0xFF {
            format!("Set {} zones to RGB colors", self.colors.len())
        } else {
            format!("Set zone {} to RGB color", self.zone_selector)
        }
    }
}

/// Brightness control command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrightnessCommand {
    /// Brightness value (0-100)
    pub brightness: u8,
}

impl BrightnessCommand {
    /// Create a new brightness command.
    pub fn new(brightness: u8) -> Self {
        Self {
            brightness: brightness.min(100), // Auto-clamp
        }
    }
}

impl HidCommand for BrightnessCommand {
    fn command_code(&self) -> CommandCode {
        CommandCode::Brightness
    }

    fn serialize(&self, buffer: &mut [u8], device_type: HidDeviceType) -> Result<usize> {
        self.validate()?;

        let report_size = device_type.report_size();
        if buffer.len() < report_size {
            return Err(Error::DeviceCommunication(format!(
                "Buffer too small: {} bytes (expected {})",
                buffer.len(),
                report_size
            )));
        }

        buffer[..report_size].fill(0);
        let mut offset = 0;

        // Add report ID for keyboards
        if device_type.includes_report_id() {
            buffer[0] = 0x00; // Report ID
            offset = 1;
        }

        // Command code and brightness
        buffer[offset] = self.command_code() as u8;
        buffer[offset + 1] = self.brightness;

        Ok(report_size)
    }

    fn validate(&self) -> Result<()> {
        if self.brightness > 100 {
            return Err(Error::DeviceCommunication(format!(
                "Invalid brightness value: {} (max 100)",
                self.brightness
            )));
        }
        Ok(())
    }

    fn description(&self) -> String {
        format!("Set brightness to {}%", self.brightness)
    }
}

/// [EXPERIMENTAL] Brightness for 8-zone Apex keyboards (Apex 3 TKL): `00 23 <0x00-0x10>`.
///
/// Source: OpenRGB `SteelSeriesApex8ZoneController.cpp` (`SetBrightness`), untested on hardware.
/// On this controller `0x22` (`CommandCode::Brightness`) selects the rainbow-wave mode instead.
/// `CommandCode` cannot hold a second `0x23` variant, so `command_code()` (used only for logging) reports
/// `PerKeyRgb`; the opcode is written from `OPCODE`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Apex8ZoneBrightnessCommand {
    /// Device brightness level (0x00-0x10).
    pub level: u8,
}

impl Apex8ZoneBrightnessCommand {
    /// Maximum device brightness level.
    pub const MAX_LEVEL: u8 = 0x10;
    /// Brightness opcode on 8-zone controllers. Same byte as the `PerKeyRgb` placeholder, unrelated meaning.
    const OPCODE: u8 = 0x23;

    /// Create from a 0-100 percentage, rounded to the nearest device level.
    pub fn from_percent(percent: u8) -> Self {
        let percent = u16::from(percent.min(100));
        Self {
            level: ((percent * u16::from(Self::MAX_LEVEL) + 50) / 100) as u8,
        }
    }
}

impl HidCommand for Apex8ZoneBrightnessCommand {
    fn command_code(&self) -> CommandCode {
        CommandCode::PerKeyRgb
    }

    fn serialize(&self, buffer: &mut [u8], device_type: HidDeviceType) -> Result<usize> {
        self.validate()?;

        let report_size = device_type.report_size();
        if buffer.len() < report_size {
            return Err(Error::DeviceCommunication(format!(
                "Buffer too small: {} bytes (expected {})",
                buffer.len(),
                report_size
            )));
        }

        buffer[..report_size].fill(0);
        let offset = usize::from(device_type.includes_report_id());
        buffer[offset] = Self::OPCODE;
        buffer[offset + 1] = self.level;

        Ok(report_size)
    }

    fn validate(&self) -> Result<()> {
        if self.level > Self::MAX_LEVEL {
            return Err(Error::DeviceCommunication(format!(
                "Invalid 8-zone brightness level: {} (max {})",
                self.level,
                Self::MAX_LEVEL
            )));
        }
        Ok(())
    }

    fn description(&self) -> String {
        format!("Set 8-zone brightness to level {}", self.level)
    }
}

/// [EXPERIMENTAL] Assign the SteelSeries (meta) key, an output report: `00 35 <hid>` (GG `meta_toggle_hid`; GG uses
/// `0xF0`). From GG's decrypted device spec (`base_apex_2022_wired`), via upstream; never sent on hardware, and GG
/// did not send it in upstream's `0x1628` capture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MetaToggleCommand {
    pub hid: u8,
}

impl HidCommand for MetaToggleCommand {
    fn command_code(&self) -> CommandCode {
        CommandCode::MetaToggle
    }

    fn serialize(&self, buffer: &mut [u8], _device_type: HidDeviceType) -> Result<usize> {
        self.validate()?;
        check_report_buffer(buffer, KEYBOARD_REPORT_SIZE)?;
        let report = &mut buffer[..KEYBOARD_REPORT_SIZE];
        report.fill(0);
        report[1..3].copy_from_slice(&[CommandCode::MetaToggle as u8, self.hid]);
        Ok(KEYBOARD_REPORT_SIZE)
    }

    fn validate(&self) -> Result<()> {
        if self.hid == 0 {
            return Err(Error::InvalidConfig(
                "the meta key needs a non-zero HID usage".to_string(),
            ));
        }
        Ok(())
    }

    fn description(&self) -> String {
        format!("[EXPERIMENTAL] Meta key {:#04x}", self.hid)
    }
}

/// [EXPERIMENTAL] One chunk of the on-board macro data read (GG `read_macro_data`), a feature report:
/// `00 B7 <offset u16 LE> <length u16 LE>`, both counted in 4-byte events, answered by a feature-report read whose
/// data starts behind [`Self::REPLY_HEADER_LEN`] bytes. Read only. From GG's decrypted device spec
/// (`base_apex_2022_wired`) via upstream; tested upstream on `0x1628` (fw 1.19.7, Windows, 2026-11-11), not here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MacroReadCommand {
    pub offset_events: u16,
    pub len_events: u16,
}

impl MacroReadCommand {
    /// Bytes of macro data on the board (GG `macro-data-size`).
    pub const DATA_LEN: usize = 9600;
    /// Bytes per macro event.
    pub const EVENT_LEN: usize = 4;
    /// Events per chunk GG reads: 600 bytes (`macro-data-chunk-size`), so 16 chunks.
    pub const CHUNK_EVENTS: u16 = 150;
    /// Reply bytes in front of the data (GG's chunk specifier `(7 600 0)`); their meaning is not in the spec.
    pub const REPLY_HEADER_LEN: usize = 7;
    /// The opcode on the wire (the [`CommandCode`] is a tag).
    pub const WIRE_BYTE: u8 = 0xB7;
}

impl HidCommand for MacroReadCommand {
    fn command_code(&self) -> CommandCode {
        CommandCode::MacroRead
    }

    fn serialize(&self, buffer: &mut [u8], _device_type: HidDeviceType) -> Result<usize> {
        self.validate()?;
        check_report_buffer(buffer, PROFILE_CHUNK_REPORT_SIZE)?;
        let report = &mut buffer[..PROFILE_CHUNK_REPORT_SIZE];
        report.fill(0);
        report[1] = Self::WIRE_BYTE;
        report[2..4].copy_from_slice(&self.offset_events.to_le_bytes());
        report[4..6].copy_from_slice(&self.len_events.to_le_bytes());
        Ok(PROFILE_CHUNK_REPORT_SIZE)
    }

    fn validate(&self) -> Result<()> {
        let max_events = (PROFILE_CHUNK_REPORT_SIZE - Self::REPLY_HEADER_LEN) / Self::EVENT_LEN;
        let end = usize::from(self.offset_events) + usize::from(self.len_events);
        if self.len_events == 0 || usize::from(self.len_events) > max_events || end * Self::EVENT_LEN > Self::DATA_LEN {
            return Err(Error::InvalidConfig(format!(
                "macro read of {} events at event {}: a reply carries 1-{max_events}, the data holds {}",
                self.len_events,
                self.offset_events,
                Self::DATA_LEN / Self::EVENT_LEN
            )));
        }
        Ok(())
    }

    fn description(&self) -> String {
        format!(
            "[EXPERIMENTAL] Macro data read: {} events at event {}",
            self.len_events, self.offset_events
        )
    }
}

/// [EXPERIMENTAL] Layout or region query, an output report `00 F2` / `00 F5` (GG `read_layout` / `read_region`),
/// answered on the input endpoint by `00 <F2|F5> <error 0|1> <id>`. From GG's decrypted device spec
/// (`base_apex_2022_wired`) via upstream; GG sends both at startup on `0x1628`. Tested upstream on `0x1628` (fw
/// 1.19.7, Windows, 2026-11-11), not here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceQueryCommand {
    Layout,
    Region,
}

impl DeviceQueryCommand {
    /// Layout ids GG's init maps to a default region, with the spec's comment as name. The spec's `read_layout`
    /// declares `(range 0x00 0x02)` yet the same file maps id 3 to Japan.
    pub const LAYOUTS: [(u8, &'static str); 3] = [(0, "US"), (1, "European"), (3, "Japan")];

    /// The opcode on the wire (the [`CommandCode`] is a tag).
    pub fn wire_byte(self) -> u8 {
        match self {
            Self::Layout => 0xF2,
            Self::Region => 0xF5,
        }
    }

    /// `(error byte, id)` of this query's answer `[00] <F2|F5> <err> <id>`; hidapi may or may not keep the
    /// report-ID byte. `None` when `reply` is not this answer.
    pub fn parse_answer(self, reply: &[u8]) -> Option<(u8, u8)> {
        let wire = self.wire_byte();
        let at = match reply {
            [0, command, ..] if *command == wire => 1,
            [command, ..] if *command == wire => 0,
            _ => return None,
        };
        Some((*reply.get(at + 1)?, *reply.get(at + 2)?))
    }
}

impl HidCommand for DeviceQueryCommand {
    fn command_code(&self) -> CommandCode {
        match self {
            Self::Layout => CommandCode::DeviceLayout,
            Self::Region => CommandCode::DeviceRegion,
        }
    }

    fn serialize(&self, buffer: &mut [u8], _device_type: HidDeviceType) -> Result<usize> {
        check_report_buffer(buffer, KEYBOARD_REPORT_SIZE)?;
        let report = &mut buffer[..KEYBOARD_REPORT_SIZE];
        report.fill(0);
        report[1] = self.wire_byte();
        Ok(KEYBOARD_REPORT_SIZE)
    }

    fn validate(&self) -> Result<()> {
        Ok(())
    }

    fn description(&self) -> String {
        format!("[EXPERIMENTAL] {self:?} query")
    }
}

/// [EXPERIMENTAL] Region write, an output report `00 75 <region>` (GG `write_region_id`). **Writes flash**: GG
/// sends it only when the region changes. From GG's decrypted device spec (`base_apex_2022_wired`) via upstream;
/// never sent on hardware.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegionWriteCommand {
    pub region: u8,
}

impl RegionWriteCommand {
    /// Region ids GG's region transform names. The spec's `read_region` declares `(range 0x00 0x02)`, which none
    /// of these but 1 fits; the names are the ones the spec gives.
    pub const REGIONS: [(u8, &'static str); 7] = [
        (1, "us"),
        (3, "uk"),
        (4, "germany"),
        (6, "france"),
        (10, "nordic"),
        (13, "japan"),
        (20, "turkish"),
    ];
}

impl HidCommand for RegionWriteCommand {
    fn command_code(&self) -> CommandCode {
        CommandCode::RegionWrite
    }

    fn serialize(&self, buffer: &mut [u8], _device_type: HidDeviceType) -> Result<usize> {
        self.validate()?;
        check_report_buffer(buffer, KEYBOARD_REPORT_SIZE)?;
        let report = &mut buffer[..KEYBOARD_REPORT_SIZE];
        report.fill(0);
        report[1..3].copy_from_slice(&[CommandCode::RegionWrite as u8, self.region]);
        Ok(KEYBOARD_REPORT_SIZE)
    }

    fn validate(&self) -> Result<()> {
        if !Self::REGIONS.iter().any(|&(id, _)| id == self.region) {
            return Err(Error::InvalidConfig(format!(
                "region {} is not one GG's spec names (1, 3, 4, 6, 10, 13, 20)",
                self.region
            )));
        }
        Ok(())
    }

    fn description(&self) -> String {
        format!("[EXPERIMENTAL] Region write {} (writes flash)", self.region)
    }
}

/// [EXPERIMENTAL] Display commands of the 2022-firmware boards, from GG's device spec (`base_apex_2022_wired`) via
/// upstream; tested upstream on `0x1628` (Windows, fw 1.19.7, 2026-11-10), not run here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Apex2022DisplayCommand<'a> {
    /// `00 41`, output report (GG `clear_direct_write`): leave direct-mode lighting, so the board shows its stored
    /// lighting again.
    ClearDirect,
    /// `00 1F 81 <640 bytes>`, feature report (GG `oled_direct_write`): image row-major, 16 bytes per row, MSB left.
    Oled(&'a [u8; 640]),
    /// `00 38 83 00 <640 bytes>`, feature report: the on-board OLED image, **which the board keeps**. The frame GG
    /// sends when the OLED image is changed in its UI (upstream USBPcap, `0x1628`, fw 1.19.7, 2026-11-10: `1F 82`
    /// first, then this, then an on-board profile rewrite). OpenGG, like upstream, sends this frame alone: whether
    /// the image survives a power cycle without the profile rewrite is unknown. Wire byte `0x38` is
    /// [`CommandCode::AnalogKeys`].
    OnboardImage(&'a [u8; 640]),
    /// `00 1F 82`, output report (GG `oled_reset_direct_write`): hand the OLED back to the firmware.
    OledReset,
    /// `00 <0A | mask> <640 bytes>` in a 642-byte feature report (GG `oled_direct_write` of the wireless TKLs,
    /// `apex_pro_tkl_wireless_shared` / `_2024_shared`): mask `0x40` through the receiver, `0x00` over the cable.
    /// The bytes are already in the model's layout.
    WirelessOled { receiver: bool, image: &'a [u8; 640] },
    /// `00 <0B | mask>` in a 642-byte feature report (GG `oled_reset_direct_write` of the wireless TKLs). Through
    /// the receiver this is the `0x4B` OpenRGB sent as an "init".
    WirelessOledReset { receiver: bool },
}

impl Apex2022DisplayCommand<'_> {
    /// Wire byte of [`Self::ClearDirect`]; its [`CommandCode`] is the tag `0xF7`, because `0x41` already belongs to
    /// [`CommandCode::ApexProfileVolatile`].
    pub const CLEAR_DIRECT_WIRE: u8 = 0x41;

    /// Report-ID byte plus the 641 bytes of a wireless Apex 2022 feature report.
    pub const WIRELESS_REPORT_SIZE: usize = 642;

    /// Whether the frame is a feature report (`true`) or an output report.
    pub fn is_feature(&self) -> bool {
        matches!(
            self,
            Self::Oled(_) | Self::OnboardImage(_) | Self::WirelessOled { .. } | Self::WirelessOledReset { .. }
        )
    }

    /// The command mask of a wireless frame: `0x40` through the receiver.
    fn mask(receiver: bool) -> u8 {
        if receiver { 0x40 } else { 0x00 }
    }

    /// Whether the frame changes what the board keeps after unplugging.
    pub fn is_persistent(&self) -> bool {
        matches!(self, Self::OnboardImage(_))
    }
}

impl HidCommand for Apex2022DisplayCommand<'_> {
    fn command_code(&self) -> CommandCode {
        match self {
            Self::ClearDirect => CommandCode::Apex2023DirectClear,
            Self::Oled(_) | Self::OledReset | Self::WirelessOled { .. } | Self::WirelessOledReset { .. } => {
                CommandCode::Apex2023Oled
            }
            Self::OnboardImage(_) => CommandCode::AnalogKeys,
        }
    }

    fn serialize(&self, buffer: &mut [u8], _device_type: HidDeviceType) -> Result<usize> {
        let len = match self {
            Self::WirelessOled { .. } | Self::WirelessOledReset { .. } => Self::WIRELESS_REPORT_SIZE,
            _ if self.is_feature() => PROFILE_CHUNK_REPORT_SIZE,
            _ => KEYBOARD_REPORT_SIZE,
        };
        check_report_buffer(buffer, len)?;
        let report = &mut buffer[..len];
        report.fill(0);
        match self {
            Self::ClearDirect => report[1] = Self::CLEAR_DIRECT_WIRE,
            Self::Oled(bitmap) => {
                report[1..3].copy_from_slice(&[CommandCode::Apex2023Oled as u8, 0x81]);
                report[3..3 + bitmap.len()].copy_from_slice(&bitmap[..]);
            }
            Self::OledReset => report[1..3].copy_from_slice(&[CommandCode::Apex2023Oled as u8, 0x82]),
            Self::OnboardImage(bitmap) => {
                report[1..3].copy_from_slice(&[CommandCode::AnalogKeys as u8, 0x83]);
                report[4..4 + bitmap.len()].copy_from_slice(&bitmap[..]);
            }
            Self::WirelessOled { receiver, image } => {
                report[1] = 0x0A | Self::mask(*receiver);
                report[2..2 + image.len()].copy_from_slice(&image[..]);
            }
            Self::WirelessOledReset { receiver } => report[1] = 0x0B | Self::mask(*receiver),
        }
        Ok(len)
    }

    fn validate(&self) -> Result<()> {
        Ok(())
    }

    fn description(&self) -> String {
        match self {
            Self::ClearDirect => "[EXPERIMENTAL] Leave direct-mode lighting".to_string(),
            Self::Oled(_) => "[EXPERIMENTAL] OLED direct write, 640 bytes".to_string(),
            Self::OledReset => "[EXPERIMENTAL] OLED reset to firmware".to_string(),
            Self::OnboardImage(_) => "[EXPERIMENTAL] OLED on-board image, 640 bytes (kept by the board)".to_string(),
            Self::WirelessOled { .. } => "[EXPERIMENTAL] Wireless OLED direct write, 640 bytes".to_string(),
            Self::WirelessOledReset { .. } => "[EXPERIMENTAL] Wireless OLED reset to firmware".to_string(),
        }
    }
}

/// [EXPERIMENTAL] One chunk of the 2022-firmware on-board profile **read** (GG `flashfs-read-payload`): `00 | 83 01 | fs id | size
/// u16 LE | offset u32 LE | zero padding` in a 645-byte feature report, answered by a feature-report read whose data
/// starts behind a 3-byte header. File id of profile slot N is `0x80 + N`. Read only. From GG's spec
/// (`base_apex_2022_wired` `read_onboard_profile_N`), via upstream; tested upstream on `0x1628` (fw 1.19.7,
/// 2026-11-10): all five slots read back with a matching CRC, reply header `00 83 00`. Not run here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gen3ProfileReadCommand {
    pub fs_id: u8,
    pub size: u16,
    pub offset: u32,
}

impl Gen3ProfileReadCommand {
    /// Bytes GG asks for per chunk (`onboard-profile-chunk-size`).
    pub const CHUNK_LEN: u16 = 500;
    /// File id of profile slot 0 (`config-fs-profile-1`).
    pub const FIRST_PROFILE_FS: u8 = 0x80;
    /// Profile slots the spec's `read_onboard_profile_0..4` cover.
    pub const SLOTS: u8 = 5;
    /// Reply bytes in front of the data (GG's chunk specifier `(3 500 0)`); their meaning is unknown.
    pub const REPLY_HEADER_LEN: usize = 3;
    /// Pause GG sets between commands of an on-board read (`time-between-commands-onboard-override`).
    pub const COMMAND_GAP_MS: u64 = 13;
}

impl HidCommand for Gen3ProfileReadCommand {
    fn command_code(&self) -> CommandCode {
        CommandCode::Gen3ProfileRead
    }

    fn serialize(&self, buffer: &mut [u8], _device_type: HidDeviceType) -> Result<usize> {
        self.validate()?;
        check_report_buffer(buffer, PROFILE_CHUNK_REPORT_SIZE)?;
        let report = &mut buffer[..PROFILE_CHUNK_REPORT_SIZE];
        report.fill(0);
        report[1..4].copy_from_slice(&[CommandCode::OnboardBufferRead as u8, 0x01, self.fs_id]);
        report[4..6].copy_from_slice(&self.size.to_le_bytes());
        report[6..10].copy_from_slice(&self.offset.to_le_bytes());
        Ok(PROFILE_CHUNK_REPORT_SIZE)
    }

    fn validate(&self) -> Result<()> {
        let max = PROFILE_CHUNK_REPORT_SIZE - 1 - Self::REPLY_HEADER_LEN;
        if self.size == 0 || usize::from(self.size) > max {
            return Err(Error::InvalidConfig(format!(
                "profile read of {} bytes: a reply carries 1-{max}",
                self.size
            )));
        }
        if !(Self::FIRST_PROFILE_FS..Self::FIRST_PROFILE_FS + Self::SLOTS).contains(&self.fs_id) {
            return Err(Error::InvalidConfig(format!(
                "file id {:#04x} is not a profile slot (0x80-0x84)",
                self.fs_id
            )));
        }
        Ok(())
    }

    fn description(&self) -> String {
        format!(
            "Gen3 profile read: file {:#04x} offset {} size {}",
            self.fs_id, self.offset, self.size
        )
    }
}

/// [EXPERIMENTAL] Analog layer an [`AnalogKeyCommand::HallThresholds`] frame sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum HallLayer {
    /// Primary actuation (GG `hall_thresholds`).
    Primary = 0x00,
    /// Second actuation point (GG `second_actuation_thresholds`).
    Second = 0x02,
}

/// [EXPERIMENTAL] One rapid-tap key pair (GG `rapid_tap_pair`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RapidTapPair {
    pub hid_1: u8,
    pub hid_2: u8,
    /// 0-3; what each value does is unknown.
    pub mode: u8,
    /// GG `report_both_keys`, sent as bit 7 of the mode byte.
    pub report_both: bool,
}

/// Live analog-key settings of the 2022-firmware Apex boards (wired Apex Pro TKL 2023, `0x1628`): `00 38 <sub> ...`.
/// Read from GG's decrypted device spec (`apex_pro_tkl_2022`, 2026-10-24), via upstream. Only a `38 61` layer-0
/// frame with one distance (0.1 mm) on every key was sent on hardware (upstream, Windows, fw 1.19.7, 2026-10-25);
/// other distances, per-key frames, layer 2, `38 62/65/66/67` and Linux are `[EXPERIMENTAL]`. Per-key frames carry every analog key: the count byte is a spec constant, so a frame cannot
/// address one key alone. Whether a setting survives a power cycle is unknown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnalogKeyCommand<'a> {
    /// `61 n layer {hid, h, l}*n`, a feature report. `h`/`l` are the raw hall pair of the profile tables.
    HallThresholds { layer: HallLayer, keys: &'a [(u8, u8, u8)] },
    /// `62 n {hid, mode}*n`, a feature report; mode is one of 0, 2, 3, 4.
    ReleaseMode(&'a [(u8, u8)]),
    /// `65 n {hid, sensitivity}*n`, a feature report; the unit of the sensitivity is unknown.
    RapidTriggerSensitivity(&'a [(u8, u8)]),
    /// `66 <0|1>`, an output report.
    RapidTapEnable(bool),
    /// `67 count {index, hid_1, hid_2, mode | 0x80 if report_both, 0, 0}*count`, an output report.
    RapidTapPairs(&'a [RapidTapPair]),
}

impl AnalogKeyCommand<'_> {
    /// Rapid-tap pairs accepted. The spec's `rapid_tap_pairs` struct holds 10; upstream's owner reports the keyboard
    /// supports 5 (not hardware-verified), matching the profile editor.
    pub const MAX_RAPID_TAP_PAIRS: usize = 5;
    /// Release modes the spec's `single_key_release_mode` accepts.
    pub const RELEASE_MODES: [u8; 4] = [0x00, 0x02, 0x03, 0x04];

    fn sub_command(&self) -> u8 {
        match self {
            Self::HallThresholds { .. } => 0x61,
            Self::ReleaseMode(_) => 0x62,
            Self::RapidTriggerSensitivity(_) => 0x65,
            Self::RapidTapEnable(_) => 0x66,
            Self::RapidTapPairs(_) => 0x67,
        }
    }

    /// Whether the frame is a feature report (`true`) or an output report.
    pub fn is_feature(&self) -> bool {
        matches!(
            self,
            Self::HallThresholds { .. } | Self::ReleaseMode(_) | Self::RapidTriggerSensitivity(_)
        )
    }

    /// Bytes on the wire including the report-ID byte.
    pub fn report_len(&self) -> usize {
        if self.is_feature() {
            PROFILE_CHUNK_REPORT_SIZE
        } else {
            KEYBOARD_REPORT_SIZE
        }
    }

    fn body(&self) -> Vec<u8> {
        match *self {
            Self::HallThresholds { layer, keys } => {
                let mut body = vec![keys.len() as u8, layer as u8];
                body.extend(keys.iter().flat_map(|&(hid, h, l)| [hid, h, l]));
                body
            }
            Self::ReleaseMode(keys) | Self::RapidTriggerSensitivity(keys) => {
                let mut body = vec![keys.len() as u8];
                body.extend(keys.iter().flat_map(|&(hid, value)| [hid, value]));
                body
            }
            Self::RapidTapEnable(on) => vec![u8::from(on)],
            Self::RapidTapPairs(pairs) => {
                let mut body = vec![pairs.len() as u8];
                for (index, pair) in pairs.iter().enumerate() {
                    let mode = pair.mode | if pair.report_both { 0x80 } else { 0x00 };
                    body.extend([index as u8, pair.hid_1, pair.hid_2, mode, 0, 0]);
                }
                body
            }
        }
    }

    fn keys(&self) -> Vec<u8> {
        match *self {
            Self::HallThresholds { keys, .. } => keys.iter().map(|k| k.0).collect(),
            Self::ReleaseMode(keys) | Self::RapidTriggerSensitivity(keys) => keys.iter().map(|k| k.0).collect(),
            Self::RapidTapEnable(_) | Self::RapidTapPairs(_) => Vec::new(),
        }
    }
}

impl HidCommand for AnalogKeyCommand<'_> {
    fn command_code(&self) -> CommandCode {
        CommandCode::AnalogKeys
    }

    fn serialize(&self, buffer: &mut [u8], _device_type: HidDeviceType) -> Result<usize> {
        self.validate()?;
        let len = self.report_len();
        check_report_buffer(buffer, len)?;
        let report = &mut buffer[..len];
        report.fill(0);
        report[1] = CommandCode::AnalogKeys as u8;
        report[2] = self.sub_command();
        let body = self.body();
        report[3..3 + body.len()].copy_from_slice(&body);
        Ok(len)
    }

    fn validate(&self) -> Result<()> {
        let keys = self.keys();
        let per_key = !matches!(self, Self::RapidTapEnable(_) | Self::RapidTapPairs(_));
        if per_key && keys.is_empty() {
            return Err(Error::InvalidConfig(
                "an analog-key frame needs at least one key".to_string(),
            ));
        }
        let mut seen = [false; 256];
        for &hid in &keys {
            if hid == 0 || std::mem::replace(&mut seen[usize::from(hid)], true) {
                return Err(Error::InvalidConfig(format!(
                    "HID usage {hid:#04x} is zero or listed twice"
                )));
            }
        }
        if let Self::ReleaseMode(keys) = self
            && let Some((hid, mode)) = keys.iter().find(|(_, m)| !Self::RELEASE_MODES.contains(m))
        {
            return Err(Error::InvalidConfig(format!(
                "release mode {mode} for {hid:#04x} is not one of 0, 2, 3, 4"
            )));
        }
        if let Self::RapidTapPairs(pairs) = self {
            if pairs.len() > Self::MAX_RAPID_TAP_PAIRS {
                return Err(Error::InvalidConfig(format!(
                    "{} rapid-tap pairs given, at most {} fit",
                    pairs.len(),
                    Self::MAX_RAPID_TAP_PAIRS
                )));
            }
            if let Some(pair) = pairs
                .iter()
                .find(|p| p.mode > 3 || p.hid_1 == 0 || p.hid_2 == 0 || p.hid_1 == p.hid_2)
            {
                return Err(Error::InvalidConfig(format!(
                    "rapid-tap pair {:#04x}/{:#04x} mode {}: needs two different keys and mode 0-3",
                    pair.hid_1, pair.hid_2, pair.mode
                )));
            }
        }
        if 3 + self.body().len() > self.report_len() || keys.len() > usize::from(u8::MAX) {
            return Err(Error::InvalidConfig(format!(
                "{} keys do not fit one {}-byte report",
                keys.len(),
                self.report_len()
            )));
        }
        Ok(())
    }

    fn description(&self) -> String {
        match self {
            Self::HallThresholds { layer, keys } => format!("Hall thresholds ({layer:?} layer), {} keys", keys.len()),
            Self::ReleaseMode(keys) => format!("Release mode, {} keys", keys.len()),
            Self::RapidTriggerSensitivity(keys) => format!("Rapid trigger sensitivity, {} keys", keys.len()),
            Self::RapidTapEnable(on) => format!("Rapid tap {}", if *on { "on" } else { "off" }),
            Self::RapidTapPairs(pairs) => format!("Rapid tap pairs, {} pairs", pairs.len()),
        }
    }
}

/// [EXPERIMENTAL] Report-ID byte plus the 32 data bytes of an Apex 3 (`0x161A`) output report (GG `chunk HIDIO 33`).
pub const APEX_3_REPORT_SIZE: usize = 33;

/// [EXPERIMENTAL] Apex 3 (`0x161A`) lighting, 33-byte output reports, from GG's decrypted device spec (`apex_3`,
/// 2026-10-25, via upstream), never sent on hardware. The spec's `save_to_flash` (`00 09 00`) is never sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Apex3Command {
    /// `00 0B 00 <R G B> x10` (GG `set_led_colors`): all ten zones.
    Colors([Color; 10]),
    /// `00 0A 00 <0..=100>` (GG `global_brightness`).
    Brightness(u8),
    /// `00 05 00 <0..=100>`: the Apex 150's `global_brightness` (spec `apex-150`, where `0A` sets one LED).
    Apex150Brightness(u8),
}

impl HidCommand for Apex3Command {
    fn command_code(&self) -> CommandCode {
        CommandCode::Apex3Lighting
    }

    fn serialize(&self, buffer: &mut [u8], _device_type: HidDeviceType) -> Result<usize> {
        self.validate()?;
        check_report_buffer(buffer, APEX_3_REPORT_SIZE)?;
        let report = &mut buffer[..APEX_3_REPORT_SIZE];
        report.fill(0);
        match self {
            Self::Colors(colors) => {
                report[1] = 0x0B;
                for (slot, color) in report[3..].as_chunks_mut::<3>().0.iter_mut().zip(colors) {
                    *slot = [color.r, color.g, color.b];
                }
            }
            Self::Brightness(level) => {
                report[1] = 0x0A;
                report[3] = *level;
            }
            Self::Apex150Brightness(level) => {
                report[1] = 0x05;
                report[3] = *level;
            }
        }
        Ok(APEX_3_REPORT_SIZE)
    }

    fn validate(&self) -> Result<()> {
        if let Self::Brightness(level) | Self::Apex150Brightness(level) = self
            && *level > 100
        {
            return Err(Error::InvalidConfig(format!(
                "Apex 3 brightness {level} out of range 0-100"
            )));
        }
        Ok(())
    }

    fn description(&self) -> String {
        match self {
            Self::Colors(_) => "Apex 3 ten-zone colours".to_string(),
            Self::Brightness(level) => format!("Apex 3 brightness {level}"),
            Self::Apex150Brightness(level) => format!("Apex 150 brightness {level}"),
        }
    }
}

/// [EXPERIMENTAL] Report-ID byte plus the 644 wire bytes of one profile chunk feature report.
pub const PROFILE_CHUNK_REPORT_SIZE: usize = 645;

/// [EXPERIMENTAL] One chunk of the on-board profile of the 2022+ family, a feature report:
/// `00 | 03 01 <file> | len u16 LE | offset u32 LE | data | zero padding`.
///
/// Layout from GG's own device specification (`base_apex_2022_wired`, `flashfs-write-payload`:
/// `[(report-id) 0x03 0x01 id (uint16->bytes size) (uint32->bytes offset) data]`) and from the USBPcap
/// captures of GG's traffic (2026-10-14). The file is the profile slot the chunk belongs to: `0x80`
/// plus the slot (`config-fs-profile-1`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileChunkCommand<'a> {
    /// The file the chunk goes into: `0x80` plus the slot of the profile.
    pub file: u8,
    /// Byte offset of `data` in the 12,500-byte profile blob.
    pub offset: u16,
    /// Chunk payload (GG always sent 500 bytes).
    pub data: &'a [u8],
}

impl ProfileChunkCommand<'_> {
    /// Largest payload seen in a chunk.
    pub const MAX_DATA_LEN: usize = 500;
    const DATA_OFFSET: usize = 10;
}

impl HidCommand for ProfileChunkCommand<'_> {
    fn command_code(&self) -> CommandCode {
        CommandCode::ProfileChunk
    }

    fn serialize(&self, buffer: &mut [u8], _device_type: HidDeviceType) -> Result<usize> {
        self.validate()?;
        if buffer.len() < PROFILE_CHUNK_REPORT_SIZE {
            return Err(Error::DeviceCommunication(format!(
                "Buffer too small: {} bytes (expected {})",
                buffer.len(),
                PROFILE_CHUNK_REPORT_SIZE
            )));
        }

        let report = &mut buffer[..PROFILE_CHUNK_REPORT_SIZE];
        report.fill(0);
        report[1] = CommandCode::ProfileChunk as u8;
        report[2] = 0x01;
        report[3] = self.file;
        report[4..6].copy_from_slice(&(self.data.len() as u16).to_le_bytes());
        // The offset is four bytes on the wire; the upper two are zero for a blob of this size.
        report[6..10].copy_from_slice(&(u32::from(self.offset)).to_le_bytes());
        report[Self::DATA_OFFSET..Self::DATA_OFFSET + self.data.len()].copy_from_slice(self.data);
        Ok(PROFILE_CHUNK_REPORT_SIZE)
    }

    fn validate(&self) -> Result<()> {
        if self.data.is_empty() || self.data.len() > Self::MAX_DATA_LEN {
            return Err(Error::DeviceCommunication(format!(
                "Profile chunk must carry 1-{} bytes, got {}",
                Self::MAX_DATA_LEN,
                self.data.len()
            )));
        }
        Ok(())
    }

    fn description(&self) -> String {
        format!("Profile chunk: {} bytes at offset {}", self.data.len(), self.offset)
    }
}

/// [EXPERIMENTAL] What a key bound to a keyboard does: GG's own vocabulary for the function byte of a
/// mapping entry.
///
/// The byte values are GG's, read out of the device specifications of the two families
/// (`base_apex_legacy` and `base_apex_2022_wired`); they are the same in both, only the names differ
/// (`combo key` on the legacy family, `KEYBOARD` on the 2022+ one).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MappingFunction {
    /// The key does nothing (`0x00`, "UNBOUND" on the 2022+ family, "deactivating button" on the legacy).
    Unbound,
    /// A mouse button (`0x01` to `0x08`, left to right on the legacy family).
    MouseButton(u8),
    /// The CPI/sensitivity control (`0x30`).
    Cpi,
    /// The mouse wheel up (`0x31`).
    WheelUp,
    /// The mouse wheel down (`0x32`).
    WheelDown,
    /// The application-control pan left (`0x33`).
    AcPanLeft,
    /// The application-control pan right (`0x34`).
    AcPanRight,
    /// One or more keyboard keys (`0x51`): the key codes carry up to four HID usages, and a binding with
    /// a single code is a plain remap.
    Keyboard,
    /// A HID consumer-page key (`0x61`), the media keys.
    Consumer,
    /// The META key (`0x62`).
    Meta,
    /// An on-board macro (`0x71`): the key codes carry the reference of the macro.
    Macro,
    /// Hand-off to external software (`0x72`); only the 2022+ family declares it.
    External,
    /// A function byte this crate does not know.
    Unknown(u8),
}

impl MappingFunction {
    /// The function byte GG writes for this action.
    pub const fn wire_byte(self) -> u8 {
        match self {
            Self::Unbound => 0x00,
            Self::MouseButton(number) => number,
            Self::Cpi => 0x30,
            Self::WheelUp => 0x31,
            Self::WheelDown => 0x32,
            Self::AcPanLeft => 0x33,
            Self::AcPanRight => 0x34,
            Self::Keyboard => 0x51,
            Self::Consumer => 0x61,
            Self::Meta => 0x62,
            Self::Macro => 0x71,
            Self::External => 0x72,
            Self::Unknown(byte) => byte,
        }
    }

    /// The action a function byte stands for.
    pub const fn from_byte(byte: u8) -> Self {
        match byte {
            0x00 => Self::Unbound,
            0x01..=0x08 => Self::MouseButton(byte),
            0x30 => Self::Cpi,
            0x31 => Self::WheelUp,
            0x32 => Self::WheelDown,
            0x33 => Self::AcPanLeft,
            0x34 => Self::AcPanRight,
            0x51 => Self::Keyboard,
            0x61 => Self::Consumer,
            0x62 => Self::Meta,
            0x71 => Self::Macro,
            0x72 => Self::External,
            other => Self::Unknown(other),
        }
    }

    /// The name of the action, as the profile editor shows it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Unbound => "deactivated",
            Self::MouseButton(number) => match number {
                1 => "mouse_left",
                2 => "mouse_right",
                3 => "mouse_middle",
                4 => "mouse_button_4",
                5 => "mouse_button_5",
                6 => "mouse_button_6",
                7 => "mouse_button_7",
                8 => "mouse_button_8",
                _ => "unknown",
            },
            Self::Cpi => "cpi",
            Self::WheelUp => "wheel_up",
            Self::WheelDown => "wheel_down",
            Self::AcPanLeft => "ac_pan_left",
            Self::AcPanRight => "ac_pan_right",
            Self::Keyboard => "combo_key",
            Self::Consumer => "media_key",
            Self::Meta => "meta",
            Self::Macro => "macro",
            Self::External => "external",
            Self::Unknown(_) => "unknown",
        }
    }
}

/// [EXPERIMENTAL] The layer of the key bindings a mapping frame writes.
///
/// GG's own device specifications name three layers of a keyboard: the binding a key has on its own, the
/// one it has while the META/Fn key is held, and the one that fires when the key is pressed past its
/// second actuation point (the "dual" bindings of the OmniPoint keys).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MappingLayer {
    /// The binding a key has on its own.
    Base,
    /// The binding a key has while the META key is held.
    Meta,
    /// The binding that fires when the key is pressed past its second actuation point.
    SecondActuation,
}

impl MappingLayer {
    /// The byte the frame carries for this layer.
    pub const fn wire_byte(self) -> u8 {
        match self {
            Self::Base => 0x00,
            Self::Meta => 0x01,
            Self::SecondActuation => 0x02,
        }
    }
}

/// [EXPERIMENTAL] One key binding as the live mapping frames carry it: the key, the function and the four
/// key codes.
///
/// The four key codes are what the action does: the HID usages of a keyboard binding (up to four keys, so a
/// longer combination has to be a macro), the consumer usage of a media key, the reference of a macro.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct MappingEntry {
    /// The HID usage code of the key this binding belongs to.
    pub hid_code: u8,
    /// What the key does.
    pub function: u8,
    /// The key codes the action uses.
    pub key_codes: [u8; 4],
}

impl MappingEntry {
    /// Bytes one entry takes on the wire.
    pub const WIRE_LEN: usize = 6;

    /// A binding that does nothing.
    pub const fn unbound(hid_code: u8) -> Self {
        Self {
            hid_code,
            function: MappingFunction::Unbound.wire_byte(),
            key_codes: [0; 4],
        }
    }

    /// A binding that emits one or more keyboard keys.
    pub const fn keyboard(hid_code: u8, keys: [u8; 4]) -> Self {
        Self {
            hid_code,
            function: MappingFunction::Keyboard.wire_byte(),
            key_codes: keys,
        }
    }

    /// The action this binding stands for.
    pub const fn action(&self) -> MappingFunction {
        MappingFunction::from_byte(self.function)
    }
}

/// [EXPERIMENTAL] The family of the mapping protocol a frame belongs to.
///
/// The two families carry the same six-byte entries under different command bytes and split them into
/// frames differently.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MappingProtocol {
    /// The legacy Apex family (Apex Pro, Apex 7, Apex 5): command bytes `0x63` and `0xE3`, a 643-byte
    /// feature report and a fixed split of 95 entries plus the rest.
    Legacy,
    /// The 2022+ family (Apex Pro TKL 2022/2023, Apex Pro Mini, Apex 9): command bytes `0x36` and `0xB6`
    /// and a feature report the board fills.
    Generation2022,
}

impl MappingProtocol {
    /// How many entries one frame of this family carries.
    ///
    /// The legacy family sends 95 entries in its first frame and the rest in a second one; the 2022+ family
    /// fills the feature report, leaving five bytes for the report ID, the command byte, the layer byte and
    /// the count byte.
    pub const fn entries_per_frame(self, feature_report_size: usize) -> usize {
        match self {
            Self::Legacy => 95,
            Self::Generation2022 => feature_report_size.saturating_sub(5) / 6,
        }
    }

    /// Bytes of the header the answer of a read carries ahead of the entries.
    ///
    /// The 2022+ family declares a five-byte header (`[report id][command][error][layer][count]`); the
    /// legacy family's answer starts one byte ahead of the entries, and what that byte holds is not
    /// declared anywhere.
    pub const fn answer_header_len(self) -> usize {
        match self {
            Self::Legacy => 1,
            Self::Generation2022 => 5,
        }
    }

    /// The command byte a write of this family carries.
    pub const fn write_command(self) -> CommandCode {
        match self {
            Self::Legacy => CommandCode::LiveMappingsWrite,
            Self::Generation2022 => CommandCode::LiveMappingsWrite2022,
        }
    }

    /// The command byte a read of this family carries.
    pub const fn read_command(self) -> CommandCode {
        match self {
            Self::Legacy => CommandCode::LiveMappingsRead,
            Self::Generation2022 => CommandCode::LiveMappingsRead2022,
        }
    }

    /// The command byte of the bitmap of the keys the META layer binds.
    ///
    /// GG writes it after the frames of the layers (`base_apex_2022_wired`, `base_apex_legacy`).
    pub const fn meta_mask_command(self) -> CommandCode {
        match self {
            Self::Legacy => CommandCode::MetaMask,
            Self::Generation2022 => CommandCode::MetaMask2022,
        }
    }
}

/// [EXPERIMENTAL] Write the live key bindings of one layer, a feature report:
/// `00 | command | layer | count | (hid fn k0 k1 k2 k3) x count`.
///
/// GG's own device specifications write a layer in as many frames as it takes: the 2022+ family fills the
/// feature report (`base_apex_2022_wired`, `write-button-mappings`), the legacy family splits the table
/// into 95 entries and the rest (`base_apex_legacy`, `part1_write_button_mappings`). A frame never carries
/// padding entries: the last one holds what is left over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MappingWriteCommand<'a> {
    /// Which family of the protocol the frame belongs to.
    pub protocol: MappingProtocol,
    /// Length of the feature report the frame is written into.
    pub report_len: usize,
    /// The layer the bindings belong to.
    pub layer: MappingLayer,
    /// The bindings of the frame, in the order the frame carries them.
    pub entries: &'a [MappingEntry],
}

impl MappingWriteCommand<'_> {
    /// How many entries one frame of this protocol carries.
    pub const fn entries_per_frame(&self) -> usize {
        self.protocol.entries_per_frame(self.report_len)
    }
}

impl HidCommand for MappingWriteCommand<'_> {
    fn command_code(&self) -> CommandCode {
        self.protocol.write_command()
    }

    fn serialize(&self, buffer: &mut [u8], _device_type: HidDeviceType) -> Result<usize> {
        self.validate()?;
        check_report_buffer(buffer, self.report_len)?;
        let report = &mut buffer[..self.report_len];
        report.fill(0);
        report[1] = self.protocol.write_command() as u8;
        report[2] = self.layer.wire_byte();
        report[3] = self.entries.len() as u8;
        for (index, entry) in self.entries.iter().enumerate() {
            let at = 4 + index * MappingEntry::WIRE_LEN;
            report[at] = entry.hid_code;
            report[at + 1] = entry.function;
            report[at + 2..at + MappingEntry::WIRE_LEN].copy_from_slice(&entry.key_codes);
        }
        Ok(self.report_len)
    }

    fn validate(&self) -> Result<()> {
        if self.entries.len() > self.entries_per_frame() {
            return Err(Error::InvalidConfig(format!(
                "a mapping frame carries at most {} entries, got {}",
                self.entries_per_frame(),
                self.entries.len()
            )));
        }
        if self.entries.len() > u8::MAX as usize {
            return Err(Error::InvalidConfig(format!(
                "a mapping frame carries at most {} entries, got {}",
                u8::MAX,
                self.entries.len()
            )));
        }
        Ok(())
    }

    fn description(&self) -> String {
        format!(
            "Live mappings: {} entries of layer 0x{:02x}",
            self.entries.len(),
            self.layer.wire_byte()
        )
    }
}

/// [EXPERIMENTAL] Read the live key bindings of one layer, a feature report:
/// `00 | command | layer | count | (hid 00 00 00 00) x count`.
///
/// The request names the keys it wants filled in: every placeholder entry carries the HID code of a key
/// and zeroes elsewhere.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MappingReadCommand<'a> {
    /// Which family of the protocol the frame belongs to.
    pub protocol: MappingProtocol,
    /// Length of the feature report the frame is written into.
    pub report_len: usize,
    /// The layer to read.
    pub layer: MappingLayer,
    /// The HID codes of the keys to read, in the order the frame carries them.
    pub hids: &'a [u8],
}

impl MappingReadCommand<'_> {
    /// How many keys one frame of this protocol asks for.
    pub const fn entries_per_frame(&self) -> usize {
        self.protocol.entries_per_frame(self.report_len)
    }
}

impl HidCommand for MappingReadCommand<'_> {
    fn command_code(&self) -> CommandCode {
        self.protocol.read_command()
    }

    fn serialize(&self, buffer: &mut [u8], _device_type: HidDeviceType) -> Result<usize> {
        self.validate()?;
        check_report_buffer(buffer, self.report_len)?;
        let report = &mut buffer[..self.report_len];
        report.fill(0);
        report[1] = self.protocol.read_command() as u8;
        report[2] = self.layer.wire_byte();
        report[3] = self.hids.len() as u8;
        for (index, hid) in self.hids.iter().enumerate() {
            report[4 + index * MappingEntry::WIRE_LEN] = *hid;
        }
        Ok(self.report_len)
    }

    fn validate(&self) -> Result<()> {
        if self.hids.len() > self.entries_per_frame() {
            return Err(Error::InvalidConfig(format!(
                "a mapping read asks for at most {} keys, got {}",
                self.entries_per_frame(),
                self.hids.len()
            )));
        }
        Ok(())
    }

    fn description(&self) -> String {
        format!(
            "Read live mappings: {} keys of layer 0x{:02x}",
            self.hids.len(),
            self.layer.wire_byte()
        )
    }
}

/// [EXPERIMENTAL] The bitmap of the keys the META layer binds, an output report:
/// `00 | command | 32 bytes`, one bit per HID code.
///
/// GG writes it after the mapping frames of a layer (`base_apex_2022_wired`, `base_apex_legacy`), and the
/// on-board profile carries the same bitmap in its lighting block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetaMaskCommand<'a> {
    /// The command byte of the family the keyboard belongs to.
    pub command: CommandCode,
    /// The bitmap: one bit per HID code.
    pub mask: &'a [u8; 32],
}

impl HidCommand for MetaMaskCommand<'_> {
    fn command_code(&self) -> CommandCode {
        self.command
    }

    fn serialize(&self, buffer: &mut [u8], _device_type: HidDeviceType) -> Result<usize> {
        self.validate()?;
        check_report_buffer(buffer, KEYBOARD_REPORT_SIZE)?;
        let report = &mut buffer[..KEYBOARD_REPORT_SIZE];
        report.fill(0);
        report[1] = self.command as u8;
        report[2..2 + self.mask.len()].copy_from_slice(self.mask);
        Ok(KEYBOARD_REPORT_SIZE)
    }

    fn validate(&self) -> Result<()> {
        match self.command {
            CommandCode::MetaMask | CommandCode::MetaMask2022 => Ok(()),
            other => Err(Error::InvalidConfig(format!("{other} is not a META bitmap command"))),
        }
    }

    fn description(&self) -> String {
        format!("META bitmap: {} bytes", self.mask.len())
    }
}

/// [EXPERIMENTAL] Erase an on-board profile slot of the 2022+ family, an output report:
/// `00 02 01 <file>`.
///
/// GG erases the slot before it writes the chunks of the profile into it (`base_apex_2022_wired`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileEraseCommand {
    /// The file the slot lives in: `0x80` plus the slot.
    pub file: u8,
}

impl HidCommand for ProfileEraseCommand {
    fn command_code(&self) -> CommandCode {
        CommandCode::ProfileErase
    }

    fn serialize(&self, buffer: &mut [u8], _device_type: HidDeviceType) -> Result<usize> {
        check_report_buffer(buffer, KEYBOARD_REPORT_SIZE)?;
        let report = &mut buffer[..KEYBOARD_REPORT_SIZE];
        report.fill(0);
        report[1] = CommandCode::ProfileErase as u8;
        report[2] = 0x01;
        report[3] = self.file;
        Ok(KEYBOARD_REPORT_SIZE)
    }

    fn validate(&self) -> Result<()> {
        Ok(())
    }

    fn description(&self) -> String {
        format!("Erase the profile file {:02X}", self.file)
    }
}

/// [EXPERIMENTAL] Validate or deploy an on-board profile slot of the 2022+ family, an output report:
/// `00 <command> <slot>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileSlotCommand {
    /// The command byte: [`CommandCode::ProfileValidate`] or [`CommandCode::ProfileDeploy`].
    pub command: CommandCode,
    /// The slot the frame names.
    pub slot: u8,
}

impl HidCommand for ProfileSlotCommand {
    fn command_code(&self) -> CommandCode {
        self.command
    }

    fn serialize(&self, buffer: &mut [u8], _device_type: HidDeviceType) -> Result<usize> {
        self.validate()?;
        check_report_buffer(buffer, KEYBOARD_REPORT_SIZE)?;
        let report = &mut buffer[..KEYBOARD_REPORT_SIZE];
        report.fill(0);
        report[1] = self.command as u8;
        report[2] = self.slot;
        Ok(KEYBOARD_REPORT_SIZE)
    }

    fn validate(&self) -> Result<()> {
        match self.command {
            CommandCode::ProfileValidate | CommandCode::ProfileDeploy => Ok(()),
            other => Err(Error::InvalidConfig(format!("{other} is not a profile slot command"))),
        }
    }

    fn description(&self) -> String {
        format!("Profile slot {}: {}", self.slot, self.command)
    }
}

/// [EXPERIMENTAL] The bindings of one layer, as the answer of a mapping read carries them.
///
/// The answer holds the family header, the entries behind it and the rest of the feature report as padding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MappingReadAnswer {
    /// The bindings, in the order the answer carried them.
    pub entries: Vec<MappingEntry>,
}

impl MappingReadAnswer {
    /// Read the entries out of an answer of a mapping read.
    ///
    /// `expected` is how many entries the answer should hold: the family header is skipped, and what is
    /// left of the answer is read in six-byte entries.
    pub fn parse(answer: &[u8], protocol: MappingProtocol, expected: usize) -> Result<Self> {
        let header = protocol.answer_header_len();
        if answer.len() < header {
            return Err(Error::DeviceCommunication(format!(
                "a mapping answer of {} bytes cannot hold the {header}-byte header",
                answer.len()
            )));
        }
        let body = &answer[header..];
        let wanted = expected * MappingEntry::WIRE_LEN;
        if body.len() < wanted {
            return Err(Error::DeviceCommunication(format!(
                "a mapping answer holds {} bytes of bindings, {wanted} expected",
                body.len()
            )));
        }
        let (chunks, _) = body[..wanted].as_chunks::<{ MappingEntry::WIRE_LEN }>();
        let entries = chunks
            .iter()
            .map(|chunk| MappingEntry {
                hid_code: chunk[0],
                function: chunk[1],
                key_codes: [chunk[2], chunk[3], chunk[4], chunk[5]],
            })
            .collect();
        Ok(Self { entries })
    }
}

/// [EXPERIMENTAL] Direct-mode lighting frame, a feature report:
/// `00 | packet id | key count | (usage R G B) x count | zero padding`, `report_len` bytes in all.
///
/// Packet id `0x40` (wired Apex Pro TKL 2023, Gen 3 and `[EXPERIMENTAL]` the Apex 9 pair), `0x61` (wireless
/// Gen 3) or `0x3A` (original Apex Pro and `[EXPERIMENTAL]` four more Gen 1 models, from OpenRGB and a
/// community fork). One frame replaces every key. Hardware evidence is thin: a solid-colour and a
/// per-key `0x40` frame were replayed on the wired Apex Pro TKL 2023 (`0x1628`, 2026-10-14 and 2026-10-21);
/// see docs/reconstructed/captures/apex-pro-tkl-2023.md.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectFrameCommand<'a> {
    /// Frame packet id: [`CommandCode::Apex2023Direct`], [`CommandCode::Apex2023DirectWireless`] (wireless
    /// receiver), [`CommandCode::RgbControl`] (`0x21`, a wireless board over its cable) or
    /// [`CommandCode::ApexGen1Direct`].
    pub packet: CommandCode,
    /// Report length including the report-ID byte (643 on GG's legacy family; 645 on the wired 2022 TKLs; 642 on
    /// the wireless family; 513 on the Apex 9 and Mini boards).
    pub report_len: usize,
    /// `(HID usage, colour)` per key, in the order the board expects.
    pub entries: &'a [(u8, Color)],
}

impl DirectFrameCommand<'_> {
    const HEADER_LEN: usize = 3;
    const ENTRY_LEN: usize = 4;
}

impl HidCommand for DirectFrameCommand<'_> {
    fn command_code(&self) -> CommandCode {
        self.packet
    }

    fn serialize(&self, buffer: &mut [u8], _device_type: HidDeviceType) -> Result<usize> {
        self.validate()?;
        check_report_buffer(buffer, self.report_len)?;
        let report = &mut buffer[..self.report_len];
        report.fill(0);
        report[1] = self.packet as u8;
        report[2] = self.entries.len() as u8;
        let (slots, _) = report[Self::HEADER_LEN..].as_chunks_mut::<4>();
        for (slot, (usage, color)) in slots.iter_mut().zip(self.entries) {
            *slot = [*usage, color.r, color.g, color.b];
        }
        Ok(self.report_len)
    }

    fn validate(&self) -> Result<()> {
        if !matches!(
            self.packet,
            CommandCode::Apex2023Direct
                | CommandCode::Apex2023DirectWireless
                | CommandCode::RgbControl
                | CommandCode::ApexGen1Direct
        ) {
            return Err(Error::InvalidConfig(format!(
                "{} is not a direct-mode frame packet id",
                self.packet
            )));
        }
        let needed = Self::HEADER_LEN + self.entries.len() * Self::ENTRY_LEN;
        if self.entries.len() > usize::from(u8::MAX) || needed > self.report_len {
            return Err(Error::InvalidConfig(format!(
                "{} direct-mode entries need {} bytes, the {}-byte report holds fewer",
                self.entries.len(),
                needed,
                self.report_len
            )));
        }
        Ok(())
    }

    fn description(&self) -> String {
        format!(
            "Direct frame {:#04x}: {} keys in {} bytes",
            self.packet as u8,
            self.entries.len(),
            self.report_len
        )
    }
}

/// [EXPERIMENTAL] One primary threshold entry observed in GG's 0x1640 table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Apex2024Threshold {
    pub hid: u8,
    pub trigger: u8,
    pub reset: u8,
}

/// [EXPERIMENTAL] GG's 643-byte feature report `00 31 47 (hid trigger reset)*68 00…`.
/// The meaning of the fixed `47` header byte is unverified; do not infer a variable count.
/// Captured on 2026-10-29 from GG, PID 0x1640. Not hardware-confirmed from OpenGG.
#[derive(Clone, Copy, Debug)]
pub struct Apex2024ThresholdCommand<'a> {
    pub entries: &'a [Apex2024Threshold],
}

impl Apex2024ThresholdCommand<'_> {
    pub const REPORT_SIZE: usize = 643;
    /// Exact nonzero usage sequence in all nine captured GG threshold tables.
    pub const KEYS: [u8; 68] = [
        0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d, 0x0e, 0x0f, 0x10, 0x11, 0x12, 0x13, 0x14, 0x15,
        0x16, 0x17, 0x18, 0x19, 0x1a, 0x1b, 0x1c, 0x1d, 0x1e, 0x1f, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27,
        0x28, 0x2a, 0x2b, 0x2c, 0x2d, 0x2e, 0x2f, 0x30, 0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x64,
        0x87, 0x88, 0x89, 0x8a, 0x8b, 0xe0, 0xe1, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7, 0xf0,
    ];
}

impl HidCommand for Apex2024ThresholdCommand<'_> {
    fn command_code(&self) -> CommandCode {
        CommandCode::Apex2024Thresholds
    }

    fn serialize(&self, buffer: &mut [u8], _device_type: HidDeviceType) -> Result<usize> {
        self.validate()?;
        check_report_buffer(buffer, Self::REPORT_SIZE)?;
        let report = &mut buffer[..Self::REPORT_SIZE];
        report.fill(0);
        report[1] = self.command_code() as u8;
        report[2] = 0x47;
        for (slot, entry) in report[3..].as_chunks_mut::<3>().0.iter_mut().zip(self.entries) {
            slot[0] = entry.hid;
            slot[1] = entry.trigger;
            slot[2] = entry.reset;
        }
        Ok(Self::REPORT_SIZE)
    }

    fn validate(&self) -> Result<()> {
        if self.entries.len() != Self::KEYS.len()
            || !self.entries.iter().zip(Self::KEYS).all(|(entry, hid)| entry.hid == hid)
        {
            return Err(Error::InvalidConfig(
                "Apex 2024 threshold writes require all 68 captured keys in exact order".to_string(),
            ));
        }
        Ok(())
    }

    fn description(&self) -> String {
        "[EXPERIMENTAL] Apex Pro 2024 primary threshold table (no read-back)".to_string()
    }
}

/// [EXPERIMENTAL] GG's `set_profile_volatile { volatile: 1 }`, observed on PID 0x1640,
/// firmware 4.16.8 on 2026-10-29. Does not upload an onboard image. Its necessity for
/// primary threshold application has not been established by an isolated replay.
#[derive(Clone, Copy, Debug)]
pub struct ApexVolatileProfileCommand;

impl HidCommand for ApexVolatileProfileCommand {
    fn command_code(&self) -> CommandCode {
        CommandCode::ApexProfileVolatile
    }

    fn serialize(&self, buffer: &mut [u8], _device_type: HidDeviceType) -> Result<usize> {
        check_report_buffer(buffer, KEYBOARD_REPORT_SIZE)?;
        let report = &mut buffer[..KEYBOARD_REPORT_SIZE];
        report.fill(0);
        report[1] = self.command_code() as u8;
        report[2] = 1;
        Ok(KEYBOARD_REPORT_SIZE)
    }

    fn validate(&self) -> Result<()> {
        Ok(())
    }

    fn description(&self) -> String {
        "[EXPERIMENTAL] Select volatile Apex profile state".to_string()
    }
}

/// [EXPERIMENTAL] Length of the screen picture the keyboards with an OLED take: 128x40 pixels, one
/// bit per pixel.
pub const SCREEN_BITMAP_LEN: usize = 640;

/// [EXPERIMENTAL] The picture on the screen of a keyboard with an OLED.
///
/// The frame is a feature report of 643 bytes: the report number, the command byte `0x65` and the
/// 640 bytes of the picture, which the board takes column by column (the byte of a pixel is its
/// column plus the row block it belongs to, `column + (row / 8) * 128`, and the bit inside the byte
/// is the row inside the block, `row % 8`).
///
/// Measured on an Apex Pro 2024 (`0x1640`) with GG running, 2026-10-26: the frame GG sends when it
/// paints the screen is `00 65 <640 bytes> 00`, and the 640 bytes are the picture GG keeps in
/// `devices.settings.oled_display.data`, byte for byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenBitmapCommand<'a> {
    /// The picture, in the byte order the board takes.
    pub bitmap: &'a [u8; SCREEN_BITMAP_LEN],
}

impl ScreenBitmapCommand<'_> {
    /// Report length including the report-ID byte.
    pub const REPORT_SIZE: usize = ONBOARD_FEATURE_REPORT_SIZE;
}

impl HidCommand for ScreenBitmapCommand<'_> {
    fn command_code(&self) -> CommandCode {
        CommandCode::ScreenBitmap
    }

    fn serialize(&self, buffer: &mut [u8], _device_type: HidDeviceType) -> Result<usize> {
        check_report_buffer(buffer, Self::REPORT_SIZE)?;
        let report = &mut buffer[..Self::REPORT_SIZE];
        report.fill(0);
        report[1] = CommandCode::ScreenBitmap as u8;
        report[2..2 + SCREEN_BITMAP_LEN].copy_from_slice(self.bitmap);
        Ok(Self::REPORT_SIZE)
    }

    fn validate(&self) -> Result<()> {
        Ok(())
    }

    fn description(&self) -> String {
        format!("Screen picture (0x65): {} bytes", SCREEN_BITMAP_LEN)
    }
}

/// The picture of a GameSense screener on the screen of a keyboard with an OLED.
///
/// The frame is the feature report of 643 bytes of [`ScreenBitmapCommand`] with the command byte
/// `0x61` instead of `0x65`: this is the frame GG sends when its screener (the System Monitor)
/// paints the panel. Read out of the device specification of GG (`gamesense_oled_display`).
///
/// **Confirmed on hardware** on an Apex Pro 2024 (`0x1640`), 2026-11-15: one frame painted the
/// whole panel with the icon and the figures of the screener.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameSenseOledDisplayCommand<'a> {
    /// The picture, in the byte order the board takes.
    pub bitmap: &'a [u8; SCREEN_BITMAP_LEN],
}

impl GameSenseOledDisplayCommand<'_> {
    /// Report length including the report-ID byte.
    pub const REPORT_SIZE: usize = ONBOARD_FEATURE_REPORT_SIZE;
}

impl HidCommand for GameSenseOledDisplayCommand<'_> {
    fn command_code(&self) -> CommandCode {
        // The byte 0x61 carries two different things in GG: it is the frame id
        // of the direct protocol and, in the feature report family, the
        // `gamesense_oled_display` command. The enum holds one value per byte,
        // so the same one is used here.
        CommandCode::Apex2023DirectWireless
    }

    fn serialize(&self, buffer: &mut [u8], _device_type: HidDeviceType) -> Result<usize> {
        check_report_buffer(buffer, Self::REPORT_SIZE)?;
        let report = &mut buffer[..Self::REPORT_SIZE];
        report.fill(0);
        report[1] = 0x61;
        report[2..2 + SCREEN_BITMAP_LEN].copy_from_slice(self.bitmap);
        Ok(Self::REPORT_SIZE)
    }

    fn validate(&self) -> Result<()> {
        Ok(())
    }

    fn description(&self) -> String {
        format!("GameSense screen picture (0x61): {} bytes", SCREEN_BITMAP_LEN)
    }
}

/// GG's `disable_gamesense_oled` (0x69): the board leaves the GameSense screen and shows its own picture again.
///
/// Confirmed on an Apex Pro Gen 3 (`0x1640`, fw 4.16.8, Windows, 2026-12-08) when sent alone, as built. GG also
/// sends it (twice) behind the picture of a configuration deploy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenCommitCommand;

impl HidCommand for ScreenCommitCommand {
    fn command_code(&self) -> CommandCode {
        CommandCode::ScreenCommit
    }

    fn serialize(&self, buffer: &mut [u8], _device_type: HidDeviceType) -> Result<usize> {
        check_report_buffer(buffer, KEYBOARD_REPORT_SIZE)?;
        let report = &mut buffer[..KEYBOARD_REPORT_SIZE];
        report.fill(0);
        report[1] = CommandCode::ScreenCommit as u8;
        Ok(KEYBOARD_REPORT_SIZE)
    }

    fn validate(&self) -> Result<()> {
        Ok(())
    }

    fn description(&self) -> String {
        "Screen commit (0x69)".to_string()
    }
}

/// [EXPERIMENTAL] GG's `restart_graphics` (`00 6A`, output report of 65, `base_apex_legacy.lisp`).
///
/// GG sends it in front of the config's picture (`00 65`) when it applies a config to an Apex Pro 2024 (`0x1640`)
/// (`schermoreset.pcapng`, 2026-12-08, GG 80, fw 4.16.8). Defined, not sent by OpenGG.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RestartGraphicsCommand;

impl HidCommand for RestartGraphicsCommand {
    fn command_code(&self) -> CommandCode {
        CommandCode::RestartGraphics
    }

    fn serialize(&self, buffer: &mut [u8], _device_type: HidDeviceType) -> Result<usize> {
        check_report_buffer(buffer, KEYBOARD_REPORT_SIZE)?;
        let report = &mut buffer[..KEYBOARD_REPORT_SIZE];
        report.fill(0);
        report[1] = CommandCode::RestartGraphics as u8;
        Ok(KEYBOARD_REPORT_SIZE)
    }

    fn validate(&self) -> Result<()> {
        Ok(())
    }

    fn description(&self) -> String {
        "Restart graphics (0x6A)".to_string()
    }
}

/// [EXPERIMENTAL] Gen 3 init feature report `00 4B` + zeros (643 bytes), sent once before the first
/// [`DirectFrameCommand`] on the models that need it. The controller needs a short pause afterwards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DirectInitCommand;
impl DirectInitCommand {
    /// Report length including the report-ID byte.
    pub const REPORT_SIZE: usize = 643;
}

impl HidCommand for DirectInitCommand {
    fn command_code(&self) -> CommandCode {
        CommandCode::Apex2023Init
    }

    fn serialize(&self, buffer: &mut [u8], _device_type: HidDeviceType) -> Result<usize> {
        check_report_buffer(buffer, Self::REPORT_SIZE)?;
        let report = &mut buffer[..Self::REPORT_SIZE];
        report.fill(0);
        report[1] = CommandCode::Apex2023Init as u8;
        Ok(Self::REPORT_SIZE)
    }

    fn validate(&self) -> Result<()> {
        Ok(())
    }

    fn description(&self) -> String {
        "Direct-mode init (0x4B)".to_string()
    }
}

/// [EXPERIMENTAL] Apex M750 feature report size, report-ID byte included.
pub const APEX_M_REPORT_SIZE: usize = 513;

/// [EXPERIMENTAL] LED slots in an Apex M750 direct frame. Which slot lights which key is unknown.
pub const APEX_M_SLOT_COUNT: usize = 132;

/// One report of the Apex M750 enable sequence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApexMEnableStep {
    First,
    Second,
    Third,
}

impl ApexMEnableStep {
    /// The sequence in the order it is sent.
    pub const ALL: [Self; 3] = [Self::First, Self::Second, Self::Third];
}

/// [EXPERIMENTAL] One report of the Apex M750 enable sequence that has to precede the first
/// [`ApexMDirectCommand`]: a 513-byte feature report, all zeros but a few bytes (indexes count the report
/// ID as 0): first `[4]=01 [6]=85`, second `[4]=03 [5]=01 [7]=FF`, third `[4]=01 [6]=85 [7]=FF`.
///
/// Layout from a community fork, untested on hardware (issue #276). Nothing here saves or persists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ApexMEnableCommand {
    pub step: ApexMEnableStep,
}

impl HidCommand for ApexMEnableCommand {
    fn command_code(&self) -> CommandCode {
        CommandCode::ApexMEnable
    }

    fn serialize(&self, buffer: &mut [u8], _device_type: HidDeviceType) -> Result<usize> {
        check_report_buffer(buffer, APEX_M_REPORT_SIZE)?;
        let report = &mut buffer[..APEX_M_REPORT_SIZE];
        report.fill(0);
        match self.step {
            ApexMEnableStep::First => {
                report[4] = 0x01;
                report[6] = 0x85;
            }
            ApexMEnableStep::Second => {
                report[4] = 0x03;
                report[5] = 0x01;
                report[7] = 0xFF;
            }
            ApexMEnableStep::Third => {
                report[4] = 0x01;
                report[6] = 0x85;
                report[7] = 0xFF;
            }
        }
        Ok(APEX_M_REPORT_SIZE)
    }

    fn validate(&self) -> Result<()> {
        Ok(())
    }

    fn description(&self) -> String {
        format!("Apex M750 enable ({:?})", self.step)
    }
}

/// [EXPERIMENTAL] Apex M750 direct frame, a 513-byte feature report: header `00 00 00 01 8E 01 03 06 16`,
/// then one `R G B` triple per slot from index 9, zero padding after. A slot that maps to no LED is
/// `FF 32 00` in the fork this comes from, but the slot-to-key map is unknown, so callers fill every slot.
///
/// Layout from a community fork, untested on hardware (issue #276).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApexMDirectCommand<'a> {
    /// Exactly [`APEX_M_SLOT_COUNT`] colours.
    pub slots: &'a [Color],
}

impl ApexMDirectCommand<'_> {
    const HEADER: [u8; 9] = [
        0x00,
        0x00,
        0x00,
        0x01,
        CommandCode::ApexMDirect as u8,
        0x01,
        0x03,
        0x06,
        0x16,
    ];
}

impl HidCommand for ApexMDirectCommand<'_> {
    fn command_code(&self) -> CommandCode {
        CommandCode::ApexMDirect
    }

    fn serialize(&self, buffer: &mut [u8], _device_type: HidDeviceType) -> Result<usize> {
        self.validate()?;
        check_report_buffer(buffer, APEX_M_REPORT_SIZE)?;
        let report = &mut buffer[..APEX_M_REPORT_SIZE];
        report.fill(0);
        report[..Self::HEADER.len()].copy_from_slice(&Self::HEADER);
        let (triples, _) = report[Self::HEADER.len()..].as_chunks_mut::<3>();
        for (triple, color) in triples.iter_mut().zip(self.slots) {
            *triple = [color.r, color.g, color.b];
        }
        Ok(APEX_M_REPORT_SIZE)
    }

    fn validate(&self) -> Result<()> {
        if self.slots.len() != APEX_M_SLOT_COUNT {
            return Err(Error::InvalidConfig(format!(
                "Apex M750 frame needs {APEX_M_SLOT_COUNT} slots, got {}",
                self.slots.len()
            )));
        }
        Ok(())
    }

    fn description(&self) -> String {
        format!("Apex M750 direct frame: {} slots", self.slots.len())
    }
}

/// Report buffer of a legacy Apex on-board profile transfer, handed to
/// the transport as `[report number][64 data bytes]` with report number 0 - the
/// `SET_REPORT wValue 0x0200 wIndex 1 wLength 64` transfer the reference capture shows.
///
/// Confirmed on hardware on an Apex 7 (`0x1612`): the firmware poll, the pull, the file open, the push, the
/// commit and the deploy all go out in this buffer and the board answers the ones the capture shows answered.
pub const ONBOARD_OUTPUT_REPORT_SIZE: usize = 65;

/// Report buffer of a legacy Apex on-board payload read: `[report number][642 data bytes]` with report
/// number 0, which is the `SET_REPORT wValue 0x0300 wLength 642` transfer the reference capture shows
/// (the kernel takes the report number out of the data stage, so the buffer is one byte longer than the
/// wire, and the 642 data bytes carry the frame zero padded).
///
/// Confirmed on hardware on an Apex 7 (`0x1612`): the payload read request and both write-side buffer writes
/// go out in this buffer.
pub const ONBOARD_FEATURE_REPORT_SIZE: usize = 643;

/// Wire bytes of a payload read-back: the `GET_REPORT wValue 0x0300 wIndex 1 wLength 642` control read
/// the reference capture shows, which is also the length to ask the transport for. On Linux the read side
/// sends the buffer length verbatim (`HIDIOCGFEATURE` hands the slice length straight to the ioctl), so
/// **ask with 642, never 643**: 642 answers, 643 makes the control transfer never complete
/// (`Connection timed out`). The kernel writes the device's report-ID byte into buffer[0], so the bytes
/// behind it are 641.
///
/// `[EXPERIMENTAL]` Wire length capture-confirmed on Windows, answering length measured on Linux.
pub const ONBOARD_READ_WIRE_BYTES: usize = 642;

/// Bytes a payload read frame may ask for. A reply report arrives as `[report ID][641 bytes]`, and a
/// header-echoing reply puts a further 5-byte header (`03 01 01 00 01`, see `READ_REPLY_HEADER_LEN` in
/// `apex_7_profile`) in front of the payload, so the payload a read can ask for tops out at
/// 642 - 1 - 5 = 636: an ask above it is a size no reply can carry.
pub const ONBOARD_MAX_READ_LEN: usize = ONBOARD_READ_WIRE_BYTES - 1 - 5;

/// Legacy Apex layout query: `f4` in a 64-byte output report, the read half of GG's `layout` API
/// (`base_apex_legacy.lisp`). The keyboard answers `<layout id> <region id>`: the layout and region GG last
/// stored with `74`. Layout 0 is ANSI, 1 ISO, 3 JIS. Decode the answer with
/// [`crate::devices::keyboards::apex_pro::gen3::editor::BoardLayout::from_reply`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OnboardLayoutQueryCommand;

impl HidCommand for OnboardLayoutQueryCommand {
    fn command_code(&self) -> CommandCode {
        CommandCode::OnboardLayoutQuery
    }

    fn serialize(&self, buffer: &mut [u8], _device_type: HidDeviceType) -> Result<usize> {
        check_report_buffer(buffer, ONBOARD_OUTPUT_REPORT_SIZE)?;
        let report = &mut buffer[..ONBOARD_OUTPUT_REPORT_SIZE];
        report.fill(0);
        report[1] = CommandCode::OnboardLayoutQuery as u8;
        Ok(ONBOARD_OUTPUT_REPORT_SIZE)
    }

    fn validate(&self) -> Result<()> {
        Ok(())
    }

    fn description(&self) -> String {
        "Onboard layout query: f4".to_string()
    }
}

/// Firmware source byte for [`OnboardFirmwareVersionCommand`]: which firmware the `90` poll asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FirmwareSource {
    /// `0x00` - the firmware running the keyboard.
    Keyboard,
    /// `0x01` - the LED controller's firmware.
    Led,
}

impl From<FirmwareSource> for u8 {
    fn from(source: FirmwareSource) -> Self {
        match source {
            FirmwareSource::Keyboard => 0x00,
            FirmwareSource::Led => 0x01,
        }
    }
}

impl fmt::Display for FirmwareSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FirmwareSource::Keyboard => write!(f, "keyboard"),
            FirmwareSource::Led => write!(f, "LED"),
        }
    }
}

/// Legacy Apex firmware-version poll: `90 <source>` in a 64-byte output report
/// (`SET_REPORT wValue 0x0200`), answered on the interrupt endpoint with the ASCII version string
/// (`34 2e 31 …` = `4.16.8` in the reference capture).
///
/// The source byte picks which firmware answers: [`FirmwareSource::Keyboard`] (`90 00`) the keyboard's,
/// [`FirmwareSource::Led`] (`90 01`) the LED controller's - both forms are in the GG capture (`90 00`
/// `90 00` answered `00 53 74 …` = `SteelSeries ...`) and both answer from an Apex 7 (`0x1612`), confirmed
/// on hardware. Decode the answer with `parse_firmware_version`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OnboardFirmwareVersionCommand {
    /// Which firmware this poll asks for.
    pub source: FirmwareSource,
}

impl OnboardFirmwareVersionCommand {
    /// GG's keyboard-firmware form (`90 00`).
    pub const KEYBOARD: Self = Self {
        source: FirmwareSource::Keyboard,
    };
    /// The LED-controller form (`90 01`).
    pub const LED: Self = Self {
        source: FirmwareSource::Led,
    };
}

impl HidCommand for OnboardFirmwareVersionCommand {
    fn command_code(&self) -> CommandCode {
        CommandCode::OnboardFirmwareVersion
    }

    fn serialize(&self, buffer: &mut [u8], _device_type: HidDeviceType) -> Result<usize> {
        check_report_buffer(buffer, ONBOARD_OUTPUT_REPORT_SIZE)?;
        let report = &mut buffer[..ONBOARD_OUTPUT_REPORT_SIZE];
        report.fill(0);
        report[1] = CommandCode::OnboardFirmwareVersion as u8;
        report[2] = self.source.into();
        Ok(ONBOARD_OUTPUT_REPORT_SIZE)
    }

    fn validate(&self) -> Result<()> {
        Ok(())
    }

    fn description(&self) -> String {
        format!(
            "Onboard firmware version poll: 90 {:02X} ({} firmware)",
            u8::from(self.source),
            self.source
        )
    }
}

/// Which driver mode [`OnboardDriverModeCommand`] asks the keyboard for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriverModeState {
    /// `0x01` - engaged. GG's engine writes it as the fourth frame of its opening chain (`6c 00 01`,
    /// `DriverModeEnable` in its init-sequence descriptor), answered by nothing.
    Engaged,
    /// `0x00` - released. GG's engine writes it at session close (`6c 00 00`); engine-side only, not in the
    /// capture.
    Released,
}

impl From<DriverModeState> for u8 {
    fn from(mode: DriverModeState) -> Self {
        match mode {
            DriverModeState::Engaged => 0x01,
            DriverModeState::Released => 0x00,
        }
    }
}

/// [EXPERIMENTAL] Legacy Apex driver mode: `6c 00 <mode>` in a 64-byte output report
/// (`SET_REPORT wValue 0x0200`). GG's engine writes [`DriverModeState::Engaged`] as the fourth frame of its
/// opening chain - `DriverModeEnable` in its init-sequence descriptor, in the read capture and answered by
/// nothing - and [`DriverModeState::Released`] at session close (engine-side, not in the capture).
///
/// The on-board profile read works without it. The engaged form was tested in the experimental
/// 0x1640 threshold writer after observing GG initialization on firmware 4.16.8 (2026-10-29).
/// That threshold replay was reported ineffective, so the GUI writer is now disabled. The Apex 3
/// family split: Apex 3 uses command `0x03` in a 33-byte report, Apex 3 TKL uses `0x6C` and opens with
/// driver mode engaged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OnboardDriverModeCommand {
    /// Driver mode to set.
    pub mode: DriverModeState,
}

impl HidCommand for OnboardDriverModeCommand {
    fn command_code(&self) -> CommandCode {
        CommandCode::OnboardDriverMode
    }

    fn serialize(&self, buffer: &mut [u8], _device_type: HidDeviceType) -> Result<usize> {
        check_report_buffer(buffer, ONBOARD_OUTPUT_REPORT_SIZE)?;
        let report = &mut buffer[..ONBOARD_OUTPUT_REPORT_SIZE];
        report.fill(0);
        report[1] = CommandCode::OnboardDriverMode as u8;
        report[3] = self.mode.into();
        Ok(ONBOARD_OUTPUT_REPORT_SIZE)
    }

    fn validate(&self) -> Result<()> {
        Ok(())
    }

    fn description(&self) -> String {
        format!("Onboard driver mode: 6c 00 {:02X}", u8::from(self.mode))
    }
}

/// Profile slots the engine accepts: `(range 1 5)` on the wire, i.e. 0-based slots 0..=4 here.
pub const ONBOARD_PROFILE_SLOT_COUNT: u8 = 5;

/// Legacy Apex on-board profile deploy: `89 <1-based profile id>` in a 64-byte output
/// report - GG's `load_profile`. Seen in the capture behind profile-file transfers (rows 83,
/// 85, 111, 121: slots 0, 1, 2, 4 going out as 1, 2, 3, 5).
///
/// **This writes to the device**: it makes the keyboard run the slot it names. `opengg onboard write` sends
/// it at the end of a write (after the 250 ms pause the descriptors' deploy API puts behind the frame) and
/// `opengg onboard load` sends it on its own; a read sends nothing. Confirmed on hardware on an Apex 7
/// (`0x1612`): the keyboard runs the slot the frame names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OnboardProfileDeployCommand {
    /// Profile slot, 0-based as everywhere in this crate; the wire id is `profile + 1`.
    pub profile: u8,
}

impl HidCommand for OnboardProfileDeployCommand {
    fn command_code(&self) -> CommandCode {
        CommandCode::OnboardProfileDeploy
    }

    fn serialize(&self, buffer: &mut [u8], _device_type: HidDeviceType) -> Result<usize> {
        self.validate()?;
        check_report_buffer(buffer, ONBOARD_OUTPUT_REPORT_SIZE)?;
        let report = &mut buffer[..ONBOARD_OUTPUT_REPORT_SIZE];
        report.fill(0);
        report[1] = CommandCode::OnboardProfileDeploy as u8;
        report[2] = self.profile.saturating_add(1);
        Ok(ONBOARD_OUTPUT_REPORT_SIZE)
    }

    fn validate(&self) -> Result<()> {
        if self.profile >= ONBOARD_PROFILE_SLOT_COUNT {
            return Err(Error::InvalidConfig(format!(
                "profile slot {} out of range (GG accepts 0..{})",
                self.profile,
                ONBOARD_PROFILE_SLOT_COUNT - 1
            )));
        }
        Ok(())
    }

    fn description(&self) -> String {
        format!(
            "Onboard profile deploy: 89 {:02X} (slot {})",
            self.profile.saturating_add(1),
            self.profile
        )
    }
}

/// Copy part of a profile file into the keyboard's resource buffer:
/// `85 | 00 | file id u16 LE | file offset u32 LE | size u16 LE | 00…` inside
/// [`ONBOARD_OUTPUT_REPORT_SIZE`]. **The pull has no reply with content**: GG follows it with one input
/// read and keeps none of the bytes (its read spec's byte specifier for the pull is zero length), and on the
/// wire that packet is the keyboard's ordinary input report - report `0x01`, all-zero on an idle keyboard, in
/// all 121 pulls of the capture. The pull is flow control; the profile bytes come from [`OnboardBufferReadCommand`].
/// Draining that packet is not optional on Linux - see `Apex7::read_pull_ack`.
///
/// Sizes and frame layout from the reference capture (121 pulls of 1024 bytes: file offsets 0, 4, 8, …
/// 44 for the schema probe, 0..11264 for full files). Confirmed on hardware on an Apex 7 (`0x1612`): the
/// pacing packet arrives as described, on a handle kept open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OnboardPayloadPullCommand {
    /// Profile file id: the file base plus the profile index, and the same ids at +0x0100 for the
    /// lighting files.
    pub fs_id: u16,
    /// Offset in the profile file.
    pub file_offset: u32,
    /// Bytes to copy into the resource buffer.
    pub size: u16,
}

impl OnboardPayloadPullCommand {
    /// Significant frame bytes behind the report number.
    pub const FRAME_LEN: usize = 10;
    /// Largest pull the capture shows, the size of the keyboard's resource buffer.
    pub const MAX_SIZE: u16 = 1024;
}

impl HidCommand for OnboardPayloadPullCommand {
    fn command_code(&self) -> CommandCode {
        CommandCode::OnboardPayloadPull
    }

    fn serialize(&self, buffer: &mut [u8], _device_type: HidDeviceType) -> Result<usize> {
        self.validate()?;
        check_report_buffer(buffer, ONBOARD_OUTPUT_REPORT_SIZE)?;
        let report = &mut buffer[..ONBOARD_OUTPUT_REPORT_SIZE];
        report.fill(0);
        report[1] = CommandCode::OnboardPayloadPull as u8;
        report[3..5].copy_from_slice(&self.fs_id.to_le_bytes());
        report[5..9].copy_from_slice(&self.file_offset.to_le_bytes());
        report[9..Self::FRAME_LEN + 1].copy_from_slice(&self.size.to_le_bytes());
        Ok(ONBOARD_OUTPUT_REPORT_SIZE)
    }

    fn validate(&self) -> Result<()> {
        if self.size > Self::MAX_SIZE {
            return Err(Error::InvalidConfig(format!(
                "pull of {} bytes exceeds the {}-byte resource buffer",
                self.size,
                Self::MAX_SIZE
            )));
        }
        Ok(())
    }

    fn description(&self) -> String {
        format!(
            "On-board pull: file {:04X} offset {} size {}",
            self.fs_id, self.file_offset, self.size
        )
    }
}

/// Read part of the keyboard's resource buffer: `83 | 00 | buffer offset u16 LE |
/// size u16 LE | 00…` inside [`ONBOARD_FEATURE_REPORT_SIZE`], sent as a feature report on report number
/// 0, and answered by a `GET_REPORT wValue 0x0300 wIndex 1 wLength 642` read-back (see
/// [`ONBOARD_FEATURE_REPORT_SIZE`]).
///
/// The reference capture shows every read answered with the file head (schema word and
/// profile name) and zeros, never the requested window. Confirmed on hardware on an Apex 7 (`0x1612`): a
/// full profile slot is collected this way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OnboardBufferReadCommand {
    /// Offset in the resource buffer.
    pub buffer_offset: u16,
    /// Bytes to return.
    pub size: u16,
}

impl OnboardBufferReadCommand {
    /// Significant frame bytes behind the report number.
    pub const FRAME_LEN: usize = 6;
}

impl HidCommand for OnboardBufferReadCommand {
    fn command_code(&self) -> CommandCode {
        CommandCode::OnboardBufferRead
    }

    fn serialize(&self, buffer: &mut [u8], _device_type: HidDeviceType) -> Result<usize> {
        self.validate()?;
        check_report_buffer(buffer, ONBOARD_FEATURE_REPORT_SIZE)?;
        let report = &mut buffer[..ONBOARD_FEATURE_REPORT_SIZE];
        report.fill(0);
        report[1] = CommandCode::OnboardBufferRead as u8;
        report[3..5].copy_from_slice(&self.buffer_offset.to_le_bytes());
        report[5..Self::FRAME_LEN + 1].copy_from_slice(&self.size.to_le_bytes());
        Ok(ONBOARD_FEATURE_REPORT_SIZE)
    }

    fn validate(&self) -> Result<()> {
        if usize::from(self.size) > ONBOARD_MAX_READ_LEN {
            return Err(Error::InvalidConfig(format!(
                "payload read of {} bytes exceeds the {} bytes a {}-byte reply report carries behind its \
                 5-byte header",
                self.size, ONBOARD_MAX_READ_LEN, ONBOARD_READ_WIRE_BYTES
            )));
        }
        Ok(())
    }

    fn description(&self) -> String {
        format!(
            "On-board payload read: buffer offset {} size {}",
            self.buffer_offset, self.size
        )
    }
}

/// Legacy Apex on-board file open: `88 | 00 | file id u16 LE | 00…` inside
/// [`ONBOARD_OUTPUT_REPORT_SIZE`], answered by the interrupt report `88 01 …`.
///
/// The engine's write API opens the profile file it is about to push (an output report
/// followed by one input read), and the Apex 7 write capture shows it as
/// `wValue 0x0200 wIndex 1 wLength 64` answered 305 ms later with `88 01 00…`. The file ids are the same
/// as on the read side: `PROFILE_FS_BASE + slot` for the profile file. Confirmed on hardware on an Apex 7
/// (`0x1612`): the board answers this frame with `88 01 …`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OnboardFileOpenCommand {
    /// Profile file id.
    pub fs_id: u16,
}

impl OnboardFileOpenCommand {
    /// Significant frame bytes behind the report number.
    pub const FRAME_LEN: usize = 4;
}

impl HidCommand for OnboardFileOpenCommand {
    fn command_code(&self) -> CommandCode {
        CommandCode::OnboardFileOpen
    }

    fn serialize(&self, buffer: &mut [u8], _device_type: HidDeviceType) -> Result<usize> {
        self.validate()?;
        check_report_buffer(buffer, ONBOARD_OUTPUT_REPORT_SIZE)?;
        let report = &mut buffer[..ONBOARD_OUTPUT_REPORT_SIZE];
        report.fill(0);
        report[1] = CommandCode::OnboardFileOpen as u8;
        report[3..Self::FRAME_LEN + 1].copy_from_slice(&self.fs_id.to_le_bytes());
        Ok(ONBOARD_OUTPUT_REPORT_SIZE)
    }

    fn validate(&self) -> Result<()> {
        if self.fs_id == 0 {
            return Err(Error::InvalidConfig(
                "the on-board file id is zero: the write API opens a profile file id, never 0".to_string(),
            ));
        }
        Ok(())
    }

    fn description(&self) -> String {
        format!("On-board file open: 88 00 {:04X}", self.fs_id)
    }
}

/// Copy payload bytes into the keyboard's resource buffer:
/// `03 | 00 | buffer offset u16 LE | size u16 LE | payload bytes` inside
/// [`ONBOARD_FEATURE_REPORT_SIZE`] (the 642-wire-byte feature report the write capture shows).
///
/// The engine's write API fills one 1024-byte window of the buffer with two of these,
/// 512 bytes each, and the Apex 7 write capture shows exactly that: every window is a write at
/// buffer offset 0 and one at 512, with no reply between them. The frame has no reply of its own; the
/// [`OnboardPayloadPushCommand`] that follows it is answered. Confirmed on hardware on an Apex 7 (`0x1612`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OnboardBufferWriteCommand<'a> {
    /// Offset in the resource buffer.
    pub buffer_offset: u16,
    /// Bytes to place there.
    pub data: &'a [u8],
}

impl OnboardBufferWriteCommand<'_> {
    /// Significant frame bytes behind the report number, before the payload.
    pub const FRAME_LEN: usize = 6;
    /// Payload bytes a write frame can carry: the feature report behind the report number and the header.
    pub const MAX_DATA_LEN: usize = ONBOARD_FEATURE_REPORT_SIZE - 1 - Self::FRAME_LEN;
}

impl HidCommand for OnboardBufferWriteCommand<'_> {
    fn command_code(&self) -> CommandCode {
        CommandCode::ProfileChunk
    }

    fn serialize(&self, buffer: &mut [u8], _device_type: HidDeviceType) -> Result<usize> {
        self.validate()?;
        check_report_buffer(buffer, ONBOARD_FEATURE_REPORT_SIZE)?;
        let report = &mut buffer[..ONBOARD_FEATURE_REPORT_SIZE];
        report.fill(0);
        report[1] = CommandCode::ProfileChunk as u8;
        let size = u16::try_from(self.data.len()).map_err(|_| {
            Error::InvalidConfig(format!(
                "a resource-buffer write of {} bytes does not fit the frame's u16 size field",
                self.data.len()
            ))
        })?;
        report[3..5].copy_from_slice(&self.buffer_offset.to_le_bytes());
        report[5..Self::FRAME_LEN + 1].copy_from_slice(&size.to_le_bytes());
        report[Self::FRAME_LEN + 1..Self::FRAME_LEN + 1 + self.data.len()].copy_from_slice(self.data);
        Ok(ONBOARD_FEATURE_REPORT_SIZE)
    }

    fn validate(&self) -> Result<()> {
        if self.data.is_empty() {
            return Err(Error::InvalidConfig(
                "a resource-buffer write carries at least one byte".to_string(),
            ));
        }
        if self.data.len() > Self::MAX_DATA_LEN {
            return Err(Error::InvalidConfig(format!(
                "resource-buffer write of {} bytes exceeds the {} bytes a {}-byte feature report carries \
                 behind its header",
                self.data.len(),
                Self::MAX_DATA_LEN,
                ONBOARD_FEATURE_REPORT_SIZE
            )));
        }
        Ok(())
    }

    fn description(&self) -> String {
        format!(
            "On-board buffer write: {} bytes at buffer offset {}",
            self.data.len(),
            self.buffer_offset
        )
    }
}

/// Copy the resource buffer into a profile file: `05 | 00 | file id u16 LE |
/// file offset u32 LE | size u16 LE | 00…` inside [`ONBOARD_OUTPUT_REPORT_SIZE`].
///
/// The write side of [`OnboardPayloadPullCommand`]'s file access: same header shape, opposite direction. The
/// engine's write API pushes one full resource buffer per window, and the Apex 7 write capture
/// answers every push with the interrupt report `05 01 00…` - the only write-side reply with content in
/// that capture. Confirmed on hardware on an Apex 7 (`0x1612`): every push of a write is answered that way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OnboardPayloadPushCommand {
    /// Profile file id: the file base plus the profile index.
    pub fs_id: u16,
    /// Offset in the profile file.
    pub file_offset: u32,
    /// Bytes to copy out of the resource buffer.
    pub size: u16,
}

impl OnboardPayloadPushCommand {
    /// Significant frame bytes behind the report number.
    pub const FRAME_LEN: usize = 10;
    /// The push size the capture shows, the size of the keyboard's resource buffer.
    pub const MAX_SIZE: u16 = 1024;
}

impl HidCommand for OnboardPayloadPushCommand {
    fn command_code(&self) -> CommandCode {
        CommandCode::OnboardPayloadPush
    }

    fn serialize(&self, buffer: &mut [u8], _device_type: HidDeviceType) -> Result<usize> {
        self.validate()?;
        check_report_buffer(buffer, ONBOARD_OUTPUT_REPORT_SIZE)?;
        let report = &mut buffer[..ONBOARD_OUTPUT_REPORT_SIZE];
        report.fill(0);
        report[1] = CommandCode::OnboardPayloadPush as u8;
        report[3..5].copy_from_slice(&self.fs_id.to_le_bytes());
        report[5..9].copy_from_slice(&self.file_offset.to_le_bytes());
        report[9..Self::FRAME_LEN + 1].copy_from_slice(&self.size.to_le_bytes());
        Ok(ONBOARD_OUTPUT_REPORT_SIZE)
    }

    fn validate(&self) -> Result<()> {
        if self.fs_id == 0 {
            return Err(Error::InvalidConfig(
                "the on-board file id is zero: a push copies into a profile file id, never 0".to_string(),
            ));
        }
        if self.size > Self::MAX_SIZE {
            return Err(Error::InvalidConfig(format!(
                "push of {} bytes exceeds the {}-byte resource buffer",
                self.size,
                Self::MAX_SIZE
            )));
        }
        Ok(())
    }

    fn description(&self) -> String {
        format!(
            "On-board push: file {:04X} offset {} size {}",
            self.fs_id, self.file_offset, self.size
        )
    }
}

/// Legacy Apex profile commit after the last push: `eb | 1-based profile id | 00…` inside
/// [`ONBOARD_OUTPUT_REPORT_SIZE`] - an **output** report, the shape the write capture shows
/// (`wValue 0x0200 wLength 64`). The engine's write API reads one input report after the frame, and that
/// report is the keyboard's ordinary idle report `01 00…`, not a commit answer.
///
/// The capture answers it with no write-specific reply. Confirmed on hardware on an Apex 7 (`0x1612`): the
/// board accepts the frame with no write-specific answer, as in the capture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OnboardFileCommitCommand {
    /// Profile slot, 0-based as everywhere in this crate; the wire byte is `profile + 1`.
    pub profile: u8,
}

impl OnboardFileCommitCommand {
    /// Significant frame bytes behind the report number.
    pub const FRAME_LEN: usize = 2;
}

impl HidCommand for OnboardFileCommitCommand {
    fn command_code(&self) -> CommandCode {
        CommandCode::OnboardFileCommit
    }

    fn serialize(&self, buffer: &mut [u8], _device_type: HidDeviceType) -> Result<usize> {
        self.validate()?;
        check_report_buffer(buffer, ONBOARD_OUTPUT_REPORT_SIZE)?;
        let report = &mut buffer[..ONBOARD_OUTPUT_REPORT_SIZE];
        report.fill(0);
        report[1] = CommandCode::OnboardFileCommit as u8;
        report[2] = self.profile.saturating_add(1);
        Ok(ONBOARD_OUTPUT_REPORT_SIZE)
    }

    fn validate(&self) -> Result<()> {
        if self.profile >= ONBOARD_PROFILE_SLOT_COUNT {
            return Err(Error::InvalidConfig(format!(
                "profile slot {} out of range (GG accepts 0..{})",
                self.profile,
                ONBOARD_PROFILE_SLOT_COUNT - 1
            )));
        }
        Ok(())
    }

    fn description(&self) -> String {
        format!(
            "On-board commit: eb {:02X} (slot {})",
            self.profile.saturating_add(1),
            self.profile
        )
    }
}

/// [EXPERIMENTAL] One-byte setting of the headsets in `headsets::nova7`: `<id> <opcode> <value>` zero padded to
/// [`HEADSET_REPORT_SIZE`], byte 0 being the hidapi report number (`00`, or `06` on the Nova Pro family). `code`
/// selects the setting; the ceiling checked here is the highest of any model (the per-model range lives in
/// `headsets::nova7::Nova7Model`), auto-off takes any minute count. Source: community forks and GG's specs, via
/// upstream; never sent from `opengg` on hardware. Never followed by the save frame `<id> 09`, which would persist
/// the setting on the headset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HeadsetSettingCommand {
    /// Report number in byte 0: `0x00`, or `0x06` on the Nova Pro family.
    pub report_id: u8,
    /// [`CommandCode::HeadsetSidetone`], [`CommandCode::HeadsetMicVolume`] or [`CommandCode::HeadsetAutoOff`].
    pub code: CommandCode,
    /// Wire value in the range `code` allows.
    pub value: u8,
}

impl HeadsetSettingCommand {
    /// Highest wire sidetone level of any model using these frames (Nova 5 family `0..=10`; Nova 7 `0..=3`).
    pub const MAX_SIDETONE: u8 = 10;
    /// Highest wire microphone volume of any model using these frames (Nova 5 family `0..=15`; Nova 7 `0..=7`).
    pub const MAX_MIC_VOLUME: u8 = 15;
}

impl HidCommand for HeadsetSettingCommand {
    fn command_code(&self) -> CommandCode {
        self.code
    }

    fn serialize(&self, buffer: &mut [u8], _device_type: HidDeviceType) -> Result<usize> {
        self.validate()?;
        check_report_buffer(buffer, HEADSET_REPORT_SIZE)?;
        let report = &mut buffer[..HEADSET_REPORT_SIZE];
        report.fill(0);
        report[0] = self.report_id;
        report[1] = self.code as u8;
        report[2] = self.value;
        Ok(HEADSET_REPORT_SIZE)
    }

    fn validate(&self) -> Result<()> {
        let max = match self.code {
            CommandCode::HeadsetSidetone => Self::MAX_SIDETONE,
            CommandCode::HeadsetMicVolume => Self::MAX_MIC_VOLUME,
            CommandCode::HeadsetAutoOff => u8::MAX,
            other => {
                return Err(Error::InvalidConfig(format!(
                    "{other} is not a headset one-byte setting"
                )));
            }
        };
        if self.value > max {
            return Err(Error::InvalidConfig(format!(
                "{} value {} out of range (0..={})",
                self.code, self.value, max
            )));
        }
        Ok(())
    }

    fn description(&self) -> String {
        format!("Headset setting {}: {}", self.code, self.value)
    }
}

/// [EXPERIMENTAL] Arctis Nova 7 family status query: `00 b0` zero padded to [`HEADSET_REPORT_SIZE`]. The
/// headset answers with an input report `b0 <power> <battery> <charge> <chat game> <chat chat> ...`.
/// Source: community forks, never sent from `opengg` on hardware.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HeadsetStatusQueryCommand;

impl HidCommand for HeadsetStatusQueryCommand {
    fn command_code(&self) -> CommandCode {
        CommandCode::HeadsetStatus
    }

    fn serialize(&self, buffer: &mut [u8], _device_type: HidDeviceType) -> Result<usize> {
        check_report_buffer(buffer, HEADSET_REPORT_SIZE)?;
        let report = &mut buffer[..HEADSET_REPORT_SIZE];
        report.fill(0);
        report[1] = CommandCode::HeadsetStatus as u8;
        Ok(HEADSET_REPORT_SIZE)
    }

    fn validate(&self) -> Result<()> {
        Ok(())
    }

    fn description(&self) -> String {
        "Headset status query".to_string()
    }
}

/// [EXPERIMENTAL] Nova Pro Wireless family battery query: `06 b7` zero padded to [`HEADSET_REPORT_SIZE`], answered
/// by `[06] b7 <headset 0..=8> <charger 0..=8> <state 1|2|4|8>` (GG spec `base_arctis_nova_pro_wireless`
/// `battery_status`, via upstream). Read upstream on a Nova Pro Wireless `0x12E0` (2026-11-21), not here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HeadsetBatteryQueryCommand {
    /// Report number in byte 0 (`0x06` on the Nova Pro family).
    pub report_id: u8,
}

impl HidCommand for HeadsetBatteryQueryCommand {
    fn command_code(&self) -> CommandCode {
        CommandCode::HeadsetProBattery
    }

    fn serialize(&self, buffer: &mut [u8], _device_type: HidDeviceType) -> Result<usize> {
        check_report_buffer(buffer, HEADSET_REPORT_SIZE)?;
        let report = &mut buffer[..HEADSET_REPORT_SIZE];
        report.fill(0);
        report[0] = self.report_id;
        report[1] = CommandCode::HeadsetProBattery as u8;
        Ok(HEADSET_REPORT_SIZE)
    }

    fn validate(&self) -> Result<()> {
        Ok(())
    }

    fn description(&self) -> String {
        "[EXPERIMENTAL] Headset battery query".to_string()
    }
}

/// First byte of a Modern-family mouse command: `base`, with [`MOUSE_DONGLE_FLAG`] set for a 2.4 GHz receiver PID.
const fn mouse_opcode(base: u8, dongle: bool) -> u8 {
    if dongle { base | MOUSE_DONGLE_FLAG } else { base }
}

/// [EXPERIMENTAL] Modern-family mouse polling rate: `00 <0x2B> <code>`, 0x6B on a 2.4 GHz receiver PID. `code` is 4 to 1 for 125
/// to 1000 Hz on most models and 3 to 0 on the wireless ones, so the model table picks it. Source: community
/// rivalcfg-derived fork. Tested upstream on `0x1870` (wired Rival 3 Gen 2, contributor, Linux, 2026-11-17) for 125 and
/// 1000 Hz, measured by counting reports; set to 125 Hz right before a replug (2026-11-18), it came back at about
/// 1000 Hz. [EXPERIMENTAL] for 250 and 500 Hz and on every other PID.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MousePollRateCommand {
    pub dongle: bool,
    pub code: u8,
}

impl MousePollRateCommand {
    /// Highest polling-rate code any Modern-family model uses.
    pub const MAX_CODE: u8 = 4;
    const LEN: usize = 3;
}

impl HidCommand for MousePollRateCommand {
    fn command_code(&self) -> CommandCode {
        CommandCode::MousePollRate
    }

    fn serialize(&self, buffer: &mut [u8], _device_type: HidDeviceType) -> Result<usize> {
        self.validate()?;
        check_report_buffer(buffer, Self::LEN)?;
        buffer[..Self::LEN].copy_from_slice(&[
            0x00,
            mouse_opcode(CommandCode::MousePollRate as u8, self.dongle),
            self.code,
        ]);
        Ok(Self::LEN)
    }

    fn validate(&self) -> Result<()> {
        if self.code > Self::MAX_CODE {
            return Err(Error::InvalidConfig(format!(
                "mouse polling-rate code {} out of range (0..={})",
                self.code,
                Self::MAX_CODE
            )));
        }
        Ok(())
    }

    fn description(&self) -> String {
        format!("Mouse polling rate code {}", self.code)
    }
}

/// [EXPERIMENTAL] Modern-family mouse battery query: `00 <0x92>`, 0xD2 on a 2.4 GHz receiver PID. The reply is
/// decoded by `mice::modern::decode_battery`. Source: community rivalcfg-derived fork, never sent from `opengg`
/// on hardware.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MouseBatteryQueryCommand {
    pub dongle: bool,
}

impl MouseBatteryQueryCommand {
    const LEN: usize = 2;
}

impl HidCommand for MouseBatteryQueryCommand {
    fn command_code(&self) -> CommandCode {
        CommandCode::MouseBattery
    }

    fn serialize(&self, buffer: &mut [u8], _device_type: HidDeviceType) -> Result<usize> {
        check_report_buffer(buffer, Self::LEN)?;
        buffer[..Self::LEN].copy_from_slice(&[0x00, mouse_opcode(CommandCode::MouseBattery as u8, self.dongle)]);
        Ok(Self::LEN)
    }

    fn validate(&self) -> Result<()> {
        Ok(())
    }

    fn description(&self) -> String {
        "Mouse battery query".to_string()
    }
}

/// [EXPERIMENTAL] Modern-family mouse polling-rate read-back: `00 <0xAB>`, zero padded to 64 bytes behind the report ID like GG's
/// and Mousework's queries. Read-only, for the wired models without a wireless mode; `mice::modern` decodes the
/// reply. Source: Mousework's read-only probe (`mousework/probe.py`), which sends `AB` to those models and maps the
/// level 1, 2, 3, 4 to 1000, 500, 250, 125 Hz. Tested upstream on `0x1870` (wired Rival 3 Gen 2, contributor, Linux,
/// 2026-11-17): `ab 01` at 1000 Hz and `ab 04` at 125 Hz, the level behind the echoed opcode. [EXPERIMENTAL] for
/// levels 2 and 3 and on the other wired-only models.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MousePollRateQueryCommand;

impl HidCommand for MousePollRateQueryCommand {
    fn command_code(&self) -> CommandCode {
        CommandCode::MousePollRateQuery
    }

    fn serialize(&self, buffer: &mut [u8], _device_type: HidDeviceType) -> Result<usize> {
        check_report_buffer(buffer, MOUSE_REPORT_BUFFER_SIZE)?;
        let report = &mut buffer[..MOUSE_REPORT_BUFFER_SIZE];
        report.fill(0);
        report[1] = CommandCode::MousePollRateQuery as u8;
        Ok(MOUSE_REPORT_BUFFER_SIZE)
    }

    fn validate(&self) -> Result<()> {
        Ok(())
    }

    fn description(&self) -> String {
        "Mouse polling-rate query".to_string()
    }
}

/// [EXPERIMENTAL] Modern-family mouse DPI, one stage: `00 <opcode> 01 <selected> <code>`. `code` is one byte, or two
/// little-endian bytes when `wide`, and is repeated for the Y axis when `per_axis`. The opcode is 0x2D, or 0x34 on
/// the Rival 3 Gen 2; a 2.4 GHz receiver PID sets [`MOUSE_DONGLE_FLAG`] on it. Source: community rivalcfg-derived
/// fork. Tested upstream on `0x1870` (wired Rival 3 Gen 2, contributor, Linux, 2026-11-17/18): 400 and 3200 DPI by feel, and
/// the mouse keeps the stage across a replug with no save command, replacing the stages it held. [EXPERIMENTAL] on
/// every other PID.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MouseDpiCommand {
    pub opcode: u8,
    pub dongle: bool,
    /// Stage the mouse switches to; the model's first preset index.
    pub selected: u8,
    pub code: u16,
    pub wide: bool,
    pub per_axis: bool,
}

impl MouseDpiCommand {
    /// DPI opcode of every Modern-family model but the Rival 3 Gen 2.
    pub const OPCODE: u8 = 0x2D;
    /// DPI opcode of the Rival 3 Gen 2.
    pub const OPCODE_RIVAL_3_GEN_2: u8 = 0x34;
}

impl HidCommand for MouseDpiCommand {
    fn command_code(&self) -> CommandCode {
        CommandCode::MouseDpi
    }

    fn serialize(&self, buffer: &mut [u8], _device_type: HidDeviceType) -> Result<usize> {
        self.validate()?;
        let code = self.code.to_le_bytes();
        let code = if self.wide { &code[..] } else { &code[..1] };
        let axes = if self.per_axis { 2 } else { 1 };
        let len = 4 + code.len() * axes;
        check_report_buffer(buffer, len)?;
        buffer[..4].copy_from_slice(&[0x00, mouse_opcode(self.opcode, self.dongle), 0x01, self.selected]);
        for axis in 0..axes {
            let start = 4 + axis * code.len();
            buffer[start..start + code.len()].copy_from_slice(code);
        }
        Ok(len)
    }

    fn validate(&self) -> Result<()> {
        if !matches!(self.opcode, Self::OPCODE | Self::OPCODE_RIVAL_3_GEN_2) {
            return Err(Error::InvalidConfig(format!(
                "{:#04x} is not a mouse DPI opcode",
                self.opcode
            )));
        }
        if !self.wide && self.code > u16::from(u8::MAX) {
            return Err(Error::InvalidConfig(format!(
                "DPI code {} does not fit in one byte",
                self.code
            )));
        }
        Ok(())
    }

    fn description(&self) -> String {
        format!("Mouse DPI code {}", self.code)
    }
}

/// [EXPERIMENTAL] Modern-family mouse DPI stages, 1 to [`Self::MAX_STAGES`] in one frame:
/// `00 <opcode> <count> <first_preset + active> <code 1> .. <code count>`, nothing padded. Each code is encoded as in
/// [`MouseDpiCommand`] (two little-endian bytes when `wide`, sent twice when `per_axis`, so `x1 y1 x2 y2 ..` with
/// both axes equal), and one stage gives that command's frame byte for byte. Source: rivalcfg master's
/// `multidpi_range_choice_xy` handler and its Rival 3 Gen 2 test vectors (2026-11-16). Tested upstream on `0x1870`
/// (wired Rival 3 Gen 2, contributor, Linux, 2026-11-17/18) for 2 stages with `active` 0 and 4 stages with `active` 1:
/// the DPI button cycles through them, and the four stages survived a replug with no save command. [EXPERIMENTAL]
/// for other counts and active stages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MouseDpiStagesCommand {
    pub opcode: u8,
    pub dongle: bool,
    /// Wire index of the first stage (0 on the Rival 3 Gen 2).
    pub first_preset: u8,
    /// Stage the mouse switches to, 0-based into `codes`.
    pub active: u8,
    /// One sensor code per stage, in the order the mouse's DPI button cycles through them.
    pub codes: Vec<u16>,
    pub wide: bool,
    pub per_axis: bool,
}

impl MouseDpiStagesCommand {
    /// Most stages one frame carries: rivalcfg's `max_preset_count` on every Modern-family model.
    pub const MAX_STAGES: usize = 5;

    /// The wire byte of the active stage.
    fn selected(&self) -> Result<u8> {
        self.first_preset.checked_add(self.active).ok_or_else(|| {
            Error::InvalidConfig(format!(
                "first preset {} plus active stage {} does not fit in one byte",
                self.first_preset, self.active
            ))
        })
    }
}

impl HidCommand for MouseDpiStagesCommand {
    fn command_code(&self) -> CommandCode {
        CommandCode::MouseDpiStages
    }

    fn serialize(&self, buffer: &mut [u8], _device_type: HidDeviceType) -> Result<usize> {
        self.validate()?;
        let count = u8::try_from(self.codes.len())
            .map_err(|_| Error::InvalidConfig(format!("{} DPI stages do not fit in one byte", self.codes.len())))?;
        let width = if self.wide { 2 } else { 1 };
        let axes = if self.per_axis { 2 } else { 1 };
        let len = 4 + self.codes.len() * width * axes;
        check_report_buffer(buffer, len)?;
        buffer[..4].copy_from_slice(&[0x00, mouse_opcode(self.opcode, self.dongle), count, self.selected()?]);
        let codes = self
            .codes
            .iter()
            .flat_map(|code| code.to_le_bytes()[..width].repeat(axes));
        for (slot, byte) in buffer[4..len].iter_mut().zip(codes) {
            *slot = byte;
        }
        Ok(len)
    }

    fn validate(&self) -> Result<()> {
        if !matches!(
            self.opcode,
            MouseDpiCommand::OPCODE | MouseDpiCommand::OPCODE_RIVAL_3_GEN_2
        ) {
            return Err(Error::InvalidConfig(format!(
                "{:#04x} is not a mouse DPI opcode",
                self.opcode
            )));
        }
        if !(1..=Self::MAX_STAGES).contains(&self.codes.len()) {
            return Err(Error::InvalidConfig(format!(
                "{} DPI stages given: a mouse takes 1 to {}",
                self.codes.len(),
                Self::MAX_STAGES
            )));
        }
        if usize::from(self.active) >= self.codes.len() {
            return Err(Error::InvalidConfig(format!(
                "active stage index {} out of range for {} stages (0..={})",
                self.active,
                self.codes.len(),
                self.codes.len() - 1
            )));
        }
        if let Some(code) = self.codes.iter().find(|code| !self.wide && **code > u16::from(u8::MAX)) {
            return Err(Error::InvalidConfig(format!(
                "DPI code {code} does not fit in one byte"
            )));
        }
        self.selected().map(|_| ())
    }

    fn description(&self) -> String {
        format!("Mouse DPI stages {:?}, stage {} active", self.codes, self.active)
    }
}

/// Where a Modern-family mouse takes the colour of one LED zone. Every layout is `<0x21> <selector> <RGB>`
/// (0x61 on a 2.4 GHz receiver PID); they differ in the selector and in how far into the frame the RGB triple
/// sits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseColorLayout {
    /// Aerox 3, Aerox 5 and Rival 3 Gen 2: one mask byte with bit `zone` set, then three zero bytes per
    /// earlier zone.
    Mask8,
    /// Rival 5: a 16-bit little-endian mask with bit `zone` set, then three zero bytes per earlier zone.
    Mask16,
    /// The wireless Aerox, Prime Wireless and Prime Mini Wireless: `01 <zone>`.
    Indexed,
    /// Prime Mini, one LED: `00`.
    Single,
}

/// [EXPERIMENTAL] Modern-family mouse LED colour for one zone, in the [`MouseColorLayout`] of the model. A 2.4 GHz receiver PID sets
/// [`MOUSE_DONGLE_FLAG`] on the opcode. Source: community rivalcfg-derived fork. Tested upstream on `0x1870` (wired Rival 3
/// Gen 2, contributor, Linux, 2026-11-16 and 2026-11-17/18) with one colour on all three zones and with one zone
/// (`zone` 0 is the front, 1 the middle, 2 the rear); [EXPERIMENTAL] on every other PID. `validate` bounds `zone` by
/// the layout only (7 for `Mask8`, 15 for `Mask16`); the model's zone count (3 on the Rival 3 Gen 2) is checked by
/// `mice::modern::MouseModel::zone_color_command`, which builds the command for one zone of a model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MouseColorCommand {
    pub layout: MouseColorLayout,
    pub dongle: bool,
    pub zone: u8,
    pub color: Color,
}

impl MouseColorCommand {
    /// Opcode of every colour frame; also [`CommandCode::RgbControl`]'s byte.
    pub const OPCODE: u8 = 0x21;

    fn max_zone(&self) -> u8 {
        match self.layout {
            MouseColorLayout::Mask8 => 7,
            MouseColorLayout::Mask16 => 15,
            MouseColorLayout::Indexed => u8::MAX,
            MouseColorLayout::Single => 0,
        }
    }
}

impl HidCommand for MouseColorCommand {
    fn command_code(&self) -> CommandCode {
        CommandCode::MouseColor
    }

    fn serialize(&self, buffer: &mut [u8], _device_type: HidDeviceType) -> Result<usize> {
        self.validate()?;
        let zone = usize::from(self.zone);
        let mut report = vec![0x00, mouse_opcode(Self::OPCODE, self.dongle)];
        match self.layout {
            MouseColorLayout::Mask8 => report.push(1u8 << self.zone),
            MouseColorLayout::Mask16 => report.extend((1u16 << self.zone).to_le_bytes()),
            MouseColorLayout::Indexed => report.extend([0x01, self.zone]),
            MouseColorLayout::Single => report.push(0x00),
        }
        if matches!(self.layout, MouseColorLayout::Mask8 | MouseColorLayout::Mask16) {
            report.resize(report.len() + 3 * zone, 0x00);
        }
        report.extend([self.color.r, self.color.g, self.color.b]);
        check_report_buffer(buffer, report.len())?;
        buffer[..report.len()].copy_from_slice(&report);
        Ok(report.len())
    }

    fn validate(&self) -> Result<()> {
        if self.zone > self.max_zone() {
            return Err(Error::InvalidConfig(format!(
                "LED zone {} out of range for layout {:?} (0..={})",
                self.zone,
                self.layout,
                self.max_zone()
            )));
        }
        Ok(())
    }

    fn description(&self) -> String {
        format!("Mouse LED zone {} colour {:?}", self.zone, self.color)
    }
}

/// [EXPERIMENTAL] Rival 600 DPI preset, output report `00 03 00 <preset> <code> 00 42`. `preset` is 1 or 2; `code` is `dpi / 100 - 1`
/// (100 to 12000 DPI = 0x00 to 0x77). Source: rivalcfg 4.17.0 `rival600` profile and its test vectors. Preset 1
/// tested upstream on `0x1724` (Linux, 2026-11-25/27: 400, 3200, 800 and 6400 DPI changed the pointer speed; after a replug
/// without the save the mouse kept none of 6400, 400 and 3200, 2026-11-27 and 12-04); preset 2 tested upstream on `0x1724`
/// (Linux, 2026-12-04: a lower value slowed the pointer once the DPI button switched to it; upstream owner's feel, DPI not
/// measured); [EXPERIMENTAL] on `0x172E`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rival600DpiCommand {
    pub preset: u8,
    pub code: u8,
}

impl Rival600DpiCommand {
    pub const MAX_CODE: u8 = 0x77;
    const LEN: usize = 7;
}

impl HidCommand for Rival600DpiCommand {
    fn command_code(&self) -> CommandCode {
        CommandCode::Rival600Dpi
    }

    fn serialize(&self, buffer: &mut [u8], _device_type: HidDeviceType) -> Result<usize> {
        self.validate()?;
        check_report_buffer(buffer, Self::LEN)?;
        buffer[..Self::LEN].copy_from_slice(&[0x00, 0x03, 0x00, self.preset, self.code, 0x00, 0x42]);
        Ok(Self::LEN)
    }

    fn validate(&self) -> Result<()> {
        if !matches!(self.preset, 1 | 2) {
            return Err(Error::InvalidConfig(format!(
                "Rival 600 DPI preset {} out of range (1 or 2)",
                self.preset
            )));
        }
        if self.code > Self::MAX_CODE {
            return Err(Error::InvalidConfig(format!(
                "Rival 600 DPI code {:#04x} out of range (0..={:#04x})",
                self.code,
                Self::MAX_CODE
            )));
        }
        Ok(())
    }

    fn description(&self) -> String {
        format!("Rival 600 DPI preset {} code {:#04x}", self.preset, self.code)
    }
}

/// [EXPERIMENTAL] Rival 600 polling rate, output report `00 04 00 <code>`, code 4 to 1 for 125 to 1000 Hz. Source: rivalcfg 4.17.0
/// `rival600` profile and its test vectors. Tested upstream on `0x1724` (Linux, 2026-11-25/27: 125, 250, 500 and 1000 Hz
/// measured as 125, 250, 500 and 997-1000 Hz movement reports; 125 Hz not kept after a replug without the save,
/// 2026-12-04); [EXPERIMENTAL] on `0x172E`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rival600PollRateCommand {
    pub code: u8,
}

impl Rival600PollRateCommand {
    const LEN: usize = 4;
}

impl HidCommand for Rival600PollRateCommand {
    fn command_code(&self) -> CommandCode {
        CommandCode::Rival600PollRate
    }

    fn serialize(&self, buffer: &mut [u8], _device_type: HidDeviceType) -> Result<usize> {
        self.validate()?;
        check_report_buffer(buffer, Self::LEN)?;
        buffer[..Self::LEN].copy_from_slice(&[0x00, 0x04, 0x00, self.code]);
        Ok(Self::LEN)
    }

    fn validate(&self) -> Result<()> {
        if !(1..=4).contains(&self.code) {
            return Err(Error::InvalidConfig(format!(
                "Rival 600 polling-rate code {} out of range (1..=4)",
                self.code
            )));
        }
        Ok(())
    }

    fn description(&self) -> String {
        format!("Rival 600 polling rate code {}", self.code)
    }
}

/// [EXPERIMENTAL] Rival 600 save, output report `00 09 00`: the mouse writes its running settings to on-board memory, so they survive
/// a replug. A persistent write: `opengg mouse save` sends it only with `--yes`. Source: rivalcfg 4.17.0 `rival600`
/// profile (`save_command`, an output report `09 00`), which sends it once after applying the settings of a run unless
/// `--no-save` is given. Tested upstream on `0x1724` (Linux, 2026-12-04: a faster DPI after `dpi 1600` (upstream owner's feel; DPI not
/// measured) and 500 Hz (median gap 2.00 ms) survived a replug after the save, and the GG lighting effect and
/// rapid-fire binding stayed); a steady blue sent by opengg and saved also survived a replug, in place of the GG lighting
/// effect, and the rapid-fire binding stayed; both DPI presets and zone colours, set and saved from the Mouse tab of
/// `opengg-gui` (which sends the same frames), also survived a replug (DPI by the upstream owner's feel, not measured; colours by
/// eye); [EXPERIMENTAL] on `0x172E`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rival600SaveCommand;

impl Rival600SaveCommand {
    const LEN: usize = 3;
}

impl HidCommand for Rival600SaveCommand {
    fn command_code(&self) -> CommandCode {
        CommandCode::Rival600Save
    }

    fn serialize(&self, buffer: &mut [u8], _device_type: HidDeviceType) -> Result<usize> {
        self.validate()?;
        check_report_buffer(buffer, Self::LEN)?;
        buffer[..Self::LEN].copy_from_slice(&[0x00, 0x09, 0x00]);
        Ok(Self::LEN)
    }

    fn validate(&self) -> Result<()> {
        Ok(())
    }

    fn description(&self) -> String {
        "Rival 600 save to on-board memory".to_string()
    }
}

/// [EXPERIMENTAL] Rival 600 steady colour for one LED, feature report `00 05 00` + 28-byte header + body. Header:
/// the LED id at offsets 0 and 5, the effect duration in ms (little endian, 1000) at 6, the repeat flag (1 for a
/// steady colour) at 22, the button-trigger mask (0) at 23 and the colour-stop count (1) at 27. Body: the start
/// colour, then one stop `<RGB> <position step 0>`. LEDs 0 to 7: wheel, logo, then the left and right strips
/// top, middle and bottom (2/3, 4/5, 6/7). Source: rivalcfg 4.17.0 `rival600` profile and `rgbgradient` handler.
/// Tested upstream on `0x1724` (Linux, upstream owner-observed: blue on all eight LEDs 2026-11-25; each LED on its own lit only
/// that LED, 0 and 7 on 2026-11-27, 1 to 6 on 2026-12-04); [EXPERIMENTAL] on `0x172E`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rival600ColorCommand {
    pub led: u8,
    pub color: Color,
}

impl Rival600ColorCommand {
    pub const LED_COUNT: u8 = 8;
    const HEADER_START: usize = 3;
    const HEADER_LEN: usize = 28;
    const DURATION_MS: u16 = 1000;
    const LEN: usize = Self::HEADER_START + Self::HEADER_LEN + 7;
}

impl HidCommand for Rival600ColorCommand {
    fn command_code(&self) -> CommandCode {
        CommandCode::Rival600Color
    }

    fn serialize(&self, buffer: &mut [u8], _device_type: HidDeviceType) -> Result<usize> {
        self.validate()?;
        check_report_buffer(buffer, Self::LEN)?;
        let report = &mut buffer[..Self::LEN];
        report.fill(0);
        report[..Self::HEADER_START].copy_from_slice(&[0x00, 0x05, 0x00]);
        let header = &mut report[Self::HEADER_START..Self::HEADER_START + Self::HEADER_LEN];
        header[0] = self.led;
        header[5] = self.led;
        header[6..8].copy_from_slice(&Self::DURATION_MS.to_le_bytes());
        header[22] = 0x01;
        header[27] = 0x01;
        let rgb = [self.color.r, self.color.g, self.color.b];
        let body = &mut report[Self::HEADER_START + Self::HEADER_LEN..];
        body[..3].copy_from_slice(&rgb);
        body[3..6].copy_from_slice(&rgb);
        Ok(Self::LEN)
    }

    fn validate(&self) -> Result<()> {
        if self.led >= Self::LED_COUNT {
            return Err(Error::InvalidConfig(format!(
                "Rival 600 LED {} out of range (0..{})",
                self.led,
                Self::LED_COUNT
            )));
        }
        Ok(())
    }

    fn description(&self) -> String {
        format!("Rival 600 LED {} colour {:?}", self.led, self.color)
    }
}

/// Reject a buffer that cannot hold a report of `report_size` bytes.
fn check_report_buffer(buffer: &[u8], report_size: usize) -> Result<()> {
    if buffer.len() < report_size {
        return Err(Error::DeviceCommunication(format!(
            "Buffer too small: {} bytes (expected {})",
            buffer.len(),
            report_size
        )));
    }
    Ok(())
}

/// Apply/Save command to commit changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApplyCommand;

impl HidCommand for ApplyCommand {
    fn command_code(&self) -> CommandCode {
        CommandCode::Apply
    }

    fn serialize(&self, buffer: &mut [u8], device_type: HidDeviceType) -> Result<usize> {
        let report_size = device_type.report_size();
        if buffer.len() < report_size {
            return Err(Error::DeviceCommunication(format!(
                "Buffer too small: {} bytes (expected {})",
                buffer.len(),
                report_size
            )));
        }

        buffer[..report_size].fill(0);
        let mut offset = 0;

        // Add report ID for keyboards
        if device_type.includes_report_id() {
            buffer[0] = 0x00; // Report ID
            offset = 1;
        }

        // Command code only
        buffer[offset] = self.command_code() as u8;

        Ok(report_size)
    }

    fn validate(&self) -> Result<()> {
        Ok(()) // Always valid
    }

    fn description(&self) -> String {
        "Apply/save current settings".to_string()
    }
}

/// Actuation point control command for adjustable actuation keyboards.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActuationCommand {
    /// Actuation point in 0.1mm increments (e.g. 4 = 0.4mm, 36 = 3.6mm)
    pub actuation_point: u8,
}

impl ActuationCommand {
    /// Create a new actuation command with the specified actuation point.
    /// Value is in 0.1mm increments (e.g. 4 = 0.4mm, 36 = 3.6mm).
    pub fn new(actuation_point: u8) -> Self {
        Self { actuation_point }
    }

    /// Create a new actuation command from millimeters.
    /// Precision is limited to 0.1mm increments.
    pub fn from_mm(mm: f32) -> Self {
        let tenths_of_mm = (mm * 10.0).round() as u8;
        Self {
            actuation_point: tenths_of_mm.min(40), // Clamp to max 4.0mm
        }
    }

    /// Convert to millimeters
    pub fn to_mm(&self) -> f32 {
        self.actuation_point as f32 / 10.0
    }
}

impl HidCommand for ActuationCommand {
    fn command_code(&self) -> CommandCode {
        CommandCode::ActuationControl
    }

    fn serialize(&self, buffer: &mut [u8], device_type: HidDeviceType) -> Result<usize> {
        self.validate()?;

        let report_size = device_type.report_size();
        if buffer.len() < report_size {
            return Err(Error::DeviceCommunication(format!(
                "Buffer too small: {} bytes (expected {})",
                buffer.len(),
                report_size
            )));
        }

        buffer[..report_size].fill(0);
        let mut offset = 0;

        // Add report ID for keyboards
        if device_type.includes_report_id() {
            buffer[0] = 0x00; // Report ID
            offset = 1;
        }

        // Command code
        buffer[offset] = self.command_code() as u8;
        offset += 1;

        // Actuation point value
        buffer[offset] = self.actuation_point;

        Ok(report_size)
    }

    fn validate(&self) -> Result<()> {
        // Validate range (0.1mm - 4.0mm in 0.1mm increments)
        if self.actuation_point == 0 || self.actuation_point > 40 {
            return Err(Error::DeviceCommunication(format!(
                "Actuation point must be between 1 (0.1mm) and 40 (4.0mm), got {}",
                self.actuation_point
            )));
        }
        Ok(())
    }

    fn description(&self) -> String {
        format!("Set actuation point to {:.1}mm", self.to_mm())
    }
}

/// Per-key RGB command for individual key targeting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PerKeyRgbCommand {
    /// Key-to-color mappings
    pub key_colors: HashMap<KeyAddress, Color>,
    /// Addressing mode
    pub addressing_mode: PerKeyAddressingMode,
}

/// Addressing mode for per-key RGB commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PerKeyAddressingMode {
    /// HID code addressing: [hid_code] [R] [G] [B] (4 bytes per key)
    /// Uses standard USB HID Usage IDs for key identification.
    /// This is the primary addressing mode for SteelSeries keyboards.
    HidCode,
    /// Legacy matrix row/column addressing (deprecated).
    /// Use HidCode instead - SteelSeries uses HID codes, not matrix coordinates.
    #[deprecated(note = "Use PerKeyAddressingMode::HidCode instead")]
    Matrix,
    /// Legacy logical key ID addressing (deprecated).
    /// Use HidCode instead - SteelSeries uses HID codes.
    #[deprecated(note = "Use PerKeyAddressingMode::HidCode instead")]
    Logical,
}

impl PerKeyRgbCommand {
    /// Maximum keys per report to fit within 64-byte payload limit
    /// Header: Report ID (1) + Cmd (1) + Count (1) = 3 bytes
    /// Key Data: HID code (1) + R (1) + G (1) + B (1) + zone (1) = 5 bytes
    /// Max Keys: (65 - 3) / 5 = 12
    pub const MAX_KEYS_PER_REPORT: usize = 12;

    /// Maximum matrix dimensions
    pub const MAX_ROWS: u8 = 32;
    pub const MAX_COLS: u8 = 32;

    /// Create a new per-key RGB command with HID code addressing.
    pub fn new(_addressing_mode: PerKeyAddressingMode) -> Self {
        Self {
            key_colors: HashMap::new(),
            addressing_mode: PerKeyAddressingMode::HidCode,
        }
    }

    /// Create a new per-key RGB command with batch ID for complex operations.
    /// Note: Batch ID is no longer used in serialization but kept for API compatibility.
    pub fn new_with_batch(_addressing_mode: PerKeyAddressingMode, _batch_id: u32) -> Self {
        Self::new(PerKeyAddressingMode::HidCode)
    }

    /// Check if this command needs fragmentation due to size limits.
    pub fn needs_fragmentation(&self) -> bool {
        self.key_colors.len() > Self::MAX_KEYS_PER_REPORT
    }

    /// Split this command into fragments that fit within report size limits.
    pub fn fragment_into_reports(&self) -> Vec<PerKeyRgbCommand> {
        let mut fragments = Vec::new();

        // Handle empty case
        if self.key_colors.is_empty() {
            return Vec::new();
        }

        let mut current_fragment = PerKeyRgbCommand {
            key_colors: HashMap::with_capacity(Self::MAX_KEYS_PER_REPORT),
            addressing_mode: self.addressing_mode,
        };

        for (address, color) in &self.key_colors {
            current_fragment.key_colors.insert(*address, *color);

            if current_fragment.key_colors.len() == Self::MAX_KEYS_PER_REPORT {
                fragments.push(current_fragment);
                current_fragment = PerKeyRgbCommand {
                    key_colors: HashMap::with_capacity(Self::MAX_KEYS_PER_REPORT),
                    addressing_mode: self.addressing_mode,
                };
            }
        }

        if !current_fragment.key_colors.is_empty() {
            fragments.push(current_fragment);
        }

        fragments
    }

    /// Create a command for a single key.
    pub fn single_key(address: KeyAddress, color: Color) -> Self {
        let mut command = Self::new(PerKeyAddressingMode::HidCode);
        command.set_key_color(address, color);
        command
    }

    /// Create a command from logical key IDs using a key mapping.
    pub fn from_logical_keys(key_colors: HashMap<KeyId, Color>, key_mapping: &KeyMapping) -> Result<Self> {
        let mut command = Self::new(PerKeyAddressingMode::HidCode);

        for (key_id, color) in key_colors {
            if let Some(address) = key_mapping.get_key_address(key_id) {
                command.set_key_color(address, color);
            } else {
                return Err(Error::DeviceCommunication(format!(
                    "Key {:?} not found in mapping",
                    key_id
                )));
            }
        }

        Ok(command)
    }

    /// Set color for a specific key address.
    pub fn set_key_color(&mut self, address: KeyAddress, color: Color) {
        self.key_colors.insert(address, color);
    }

    /// Remove a key from the command.
    pub fn remove_key(&mut self, address: KeyAddress) {
        self.key_colors.remove(&address);
    }

    /// Get all key addresses in this command.
    pub fn get_addresses(&self) -> Vec<KeyAddress> {
        self.key_colors.keys().copied().collect()
    }

    /// Get color for a specific address.
    pub fn get_key_color(&self, address: KeyAddress) -> Option<Color> {
        self.key_colors.get(&address).copied()
    }

    /// Check if this command is empty.
    pub fn is_empty(&self) -> bool {
        self.key_colors.is_empty()
    }

    /// Get the number of keys in this command.
    pub fn key_count(&self) -> usize {
        self.key_colors.len()
    }
}

impl HidCommand for PerKeyRgbCommand {
    fn command_code(&self) -> CommandCode {
        CommandCode::PerKeyRgb
    }

    fn serialize(&self, buffer: &mut [u8], device_type: HidDeviceType) -> Result<usize> {
        self.validate()?;

        let report_size = device_type.report_size();
        if buffer.len() < report_size {
            return Err(Error::DeviceCommunication(format!(
                "Buffer too small: {} bytes (expected {})",
                buffer.len(),
                report_size
            )));
        }

        buffer[..report_size].fill(0);
        let mut offset = 0;

        // Add report ID for keyboards
        if device_type.includes_report_id() {
            buffer[0] = 0x00; // Report ID
            offset = 1;
        }

        // Command code
        buffer[offset] = self.command_code() as u8;
        offset += 1;

        // Key count
        buffer[offset] = self.key_colors.len().min(255) as u8;
        offset += 1;

        match self.addressing_mode {
            PerKeyAddressingMode::HidCode => {
                // HID code addressing: [hid_code] [R] [G] [B]
                for (address, color) in &self.key_colors {
                    if offset + 4 > report_size {
                        break;
                    }

                    buffer[offset] = address.hid_code;
                    buffer[offset + 1] = color.r;
                    buffer[offset + 2] = color.g;
                    buffer[offset + 3] = color.b;
                    offset += 4;
                }
            }
            #[allow(deprecated)]
            PerKeyAddressingMode::Matrix | PerKeyAddressingMode::Logical => {
                // Deprecated modes - treat as HidCode
                for (address, color) in &self.key_colors {
                    if offset + 4 > report_size {
                        break;
                    }

                    buffer[offset] = address.hid_code;
                    buffer[offset + 1] = color.r;
                    buffer[offset + 2] = color.g;
                    buffer[offset + 3] = color.b;
                    offset += 4;
                }
            }
        }

        Ok(report_size)
    }

    fn validate(&self) -> Result<()> {
        if self.key_colors.is_empty() && !self.needs_fragmentation() {
            return Err(Error::DeviceCommunication(
                "Per-key RGB command must have at least one key".to_string(),
            ));
        }

        // Validate HID code bounds (valid range: 0x04-0xF0)
        for address in self.key_colors.keys() {
            if address.hid_code < 0x04 || address.hid_code > 0xF0 {
                return Err(Error::DeviceCommunication(format!(
                    "HID code 0x{:02X} is outside valid range (0x04-0xF0)",
                    address.hid_code
                )));
            }
        }

        // 1 (ID) + 1 (Cmd) + 1 (Count) + N*5
        let required_bytes = 1 + 1 + 1 + (self.key_colors.len() * 5);

        if required_bytes > 65 {
            return Err(Error::DeviceCommunication(format!(
                "Too many keys in command: {} keys require {} bytes (max 65)",
                self.key_colors.len(),
                required_bytes
            )));
        }

        Ok(())
    }

    fn description(&self) -> String {
        format!("Set {} keys via HID code addressing", self.key_colors.len())
    }
}

/// Builder for creating batch per-key RGB operations.
#[derive(Debug)]
pub struct PerKeyRgbBuilder {
    addressing_mode: PerKeyAddressingMode,
    key_colors: HashMap<KeyAddress, Color>,
    key_mapping: Option<KeyMapping>,
}

impl PerKeyRgbBuilder {
    /// Create a new per-key RGB builder.
    pub fn new(addressing_mode: PerKeyAddressingMode) -> Self {
        Self {
            addressing_mode,
            key_colors: HashMap::new(),
            key_mapping: None,
        }
    }

    /// Create a new per-key RGB builder with batch ID.
    pub fn new_with_batch(addressing_mode: PerKeyAddressingMode, _batch_id: u32) -> Self {
        Self::new(addressing_mode)
    }

    /// Create a builder with logical addressing support.
    pub fn with_key_mapping(key_mapping: KeyMapping) -> Self {
        Self {
            addressing_mode: PerKeyAddressingMode::HidCode,
            key_colors: HashMap::new(),
            key_mapping: Some(key_mapping),
        }
    }

    /// Create a builder with logical addressing and batch ID.
    pub fn with_key_mapping_and_batch(key_mapping: KeyMapping, _batch_id: u32) -> Self {
        Self::with_key_mapping(key_mapping)
    }

    /// Add a key by matrix address.
    pub fn add_key_matrix(&mut self, address: KeyAddress, color: Color) -> &mut Self {
        self.key_colors.insert(address, color);
        self
    }

    /// Add a key by logical ID (requires key mapping).
    pub fn add_key_logical(&mut self, key_id: KeyId, color: Color) -> Result<&mut Self> {
        if let Some(ref mapping) = self.key_mapping {
            if let Some(address) = mapping.get_key_address(key_id) {
                self.key_colors.insert(address, color);
                Ok(self)
            } else {
                Err(Error::DeviceCommunication(format!(
                    "Key {:?} not found in mapping",
                    key_id
                )))
            }
        } else {
            Err(Error::DeviceCommunication(
                "No key mapping available for logical addressing".to_string(),
            ))
        }
    }

    /// Add multiple keys with the same color.
    pub fn add_keys_batch(&mut self, addresses: &[KeyAddress], color: Color) -> &mut Self {
        for &address in addresses {
            self.key_colors.insert(address, color);
        }
        self
    }

    /// Add keys from a logical key list (requires key mapping).
    pub fn add_logical_keys(&mut self, key_ids: &[KeyId], color: Color) -> Result<&mut Self> {
        if let Some(ref mapping) = self.key_mapping {
            for &key_id in key_ids {
                if let Some(address) = mapping.get_key_address(key_id) {
                    self.key_colors.insert(address, color);
                } else {
                    return Err(Error::DeviceCommunication(format!(
                        "Key {:?} not found in mapping",
                        key_id
                    )));
                }
            }
            Ok(self)
        } else {
            Err(Error::DeviceCommunication(
                "No key mapping available for logical addressing".to_string(),
            ))
        }
    }

    /// Clear all keys.
    pub fn clear(&mut self) -> &mut Self {
        self.key_colors.clear();
        self
    }

    /// Set a region of keys to the same color.
    pub fn set_region(&mut self, start_hid: u8, count: u8, color: Color) -> &mut Self {
        for hid_code in start_hid..(start_hid + count) {
            self.key_colors.insert(KeyAddress::new(hid_code), color);
        }
        self
    }

    /// Build the final per-key RGB command.
    pub fn build(self) -> PerKeyRgbCommand {
        let mut command = PerKeyRgbCommand::new(self.addressing_mode);
        command.key_colors = self.key_colors;
        command
    }

    /// Get the current number of keys in the builder.
    pub fn key_count(&self) -> usize {
        self.key_colors.len()
    }

    /// Check if the builder is empty.
    pub fn is_empty(&self) -> bool {
        self.key_colors.is_empty()
    }
}
/// Structured HID report builder and validator.
#[derive(Debug)]
pub struct HidReportBuilder {
    device_type: HidDeviceType,
}

impl HidReportBuilder {
    /// Create a new report builder for the specified device type.
    pub fn new(device_type: HidDeviceType) -> Self {
        Self { device_type }
    }

    /// Build a report from a command.
    pub fn build_report<T: HidCommand>(&self, command: T, buffer: &mut [u8]) -> Result<usize> {
        tracing::debug!(
            "Building HID report: {} ({})",
            command.description(),
            command.command_code()
        );

        let size = command.serialize(buffer, self.device_type)?;
        let data = &buffer[..size];
        self.validate_report_size(data, size)?;

        tracing::debug!(
            "Built {} byte HID report: {:02x?}",
            data.len(),
            &data[..data.len().min(32)]
        );
        Ok(size)
    }

    /// Validate a raw HID report against the device's standard report size.
    pub fn validate_report(&self, data: &[u8]) -> Result<()> {
        self.validate_report_size(data, self.device_type.report_size())
    }

    fn validate_report_size(&self, data: &[u8], expected_size: usize) -> Result<()> {
        if data.len() != expected_size {
            return Err(Error::DeviceCommunication(format!(
                "Invalid report size: {} bytes (expected {})",
                data.len(),
                expected_size
            )));
        }

        // Check report ID for keyboards
        if self.device_type.includes_report_id() && !data.is_empty() && data[0] != 0x00 {
            tracing::warn!("Unexpected report ID: 0x{:02x} (expected 0x00)", data[0]);
        }

        // Validate command code
        let cmd_offset = if self.device_type.includes_report_id() { 1 } else { 0 };
        if data.len() > cmd_offset {
            let cmd_byte = data[cmd_offset];
            if CommandCode::from_report_byte(cmd_byte).is_none() {
                tracing::warn!("Unknown command byte: 0x{:02x}", cmd_byte);
            }
        }

        Ok(())
    }

    /// Parse a raw report to extract the command code.
    pub fn parse_command_code(&self, data: &[u8]) -> Option<CommandCode> {
        let cmd_offset = if self.device_type.includes_report_id() { 1 } else { 0 };

        if data.len() <= cmd_offset {
            return None;
        }

        CommandCode::from_report_byte(data[cmd_offset])
    }
}

/// HID error recovery system for handling hot-plug scenarios.
pub mod recovery {
    use super::*;
    use hidapi::{HidDevice, HidError};
    use std::time::{Duration, Instant};
    use thiserror::Error;
    use tracing::{debug, error, warn};

    /// Maximum number of retry attempts before marking error as permanent
    const MAX_RETRY_ATTEMPTS: u8 = 5;

    /// Base delay for exponential backoff (milliseconds)
    const BASE_BACKOFF_MS: u64 = 50;

    /// Maximum backoff delay to prevent excessive waiting
    const MAX_BACKOFF_MS: u64 = 2000;

    /// Circuit breaker threshold - errors per minute to trigger breaker
    const CIRCUIT_BREAKER_THRESHOLD: u32 = 10;

    /// Time window for circuit breaker error counting
    const CIRCUIT_BREAKER_WINDOW: Duration = Duration::from_secs(60);

    /// HID report validation and error recovery errors
    #[derive(Error, Debug, Clone)]
    pub enum HidReportError {
        #[error("Device disconnected during operation")]
        DeviceDisconnected,

        #[error("Invalid report format: {0}")]
        InvalidReport(String),

        #[error("Communication timeout after {0}ms")]
        Timeout(u64),

        #[error("Recovery failed after {0} attempts")]
        RecoveryFailed(u8),

        #[error("Circuit breaker open - too many errors ({0}/min)")]
        CircuitBreakerOpen(u32),

        #[error("Transient error: {0}")]
        Transient(String),

        #[error("Permanent error: {0}")]
        Permanent(String),
    }

    /// Categories of HID errors for appropriate recovery strategies
    #[derive(Debug, Clone, Copy, PartialEq)]
    pub enum ErrorCategory {
        /// Temporary errors that may resolve with retry
        Transient,
        /// Permanent errors requiring device reset or reconnection
        Permanent,
        /// Device physically disconnected
        Disconnected,
    }

    /// Connection health status for proactive failure detection
    #[derive(Debug, Clone)]
    pub struct ConnectionHealth {
        /// Success rate over recent operations (0.0 - 1.0)
        pub success_rate: f64,
        /// Average response time for recent operations
        pub avg_response_time_ms: f64,
        /// Number of consecutive failures
        pub consecutive_failures: u32,
        /// Last successful operation timestamp
        pub last_success: Option<Instant>,
        /// Total operations attempted
        pub total_operations: u64,
        /// Total successful operations
        pub successful_operations: u64,
    }

    impl Default for ConnectionHealth {
        fn default() -> Self {
            Self {
                success_rate: 1.0,
                avg_response_time_ms: 0.0,
                consecutive_failures: 0,
                last_success: None,
                total_operations: 0,
                successful_operations: 0,
            }
        }
    }

    impl ConnectionHealth {
        /// Check if connection is healthy enough for operations
        pub fn is_healthy(&self) -> bool {
            self.success_rate >= 0.8 && self.consecutive_failures < 3
        }

        /// Check if connection requires immediate attention
        pub fn needs_recovery(&self) -> bool {
            self.consecutive_failures >= 5 || self.success_rate < 0.5
        }

        /// Update health metrics after an operation
        pub fn record_operation(&mut self, success: bool, response_time: Duration) {
            self.total_operations += 1;

            if success {
                self.successful_operations += 1;
                self.consecutive_failures = 0;
                self.last_success = Some(Instant::now());
            } else {
                self.consecutive_failures += 1;
            }

            // Update success rate (sliding window approach)
            self.success_rate = self.successful_operations as f64 / self.total_operations as f64;

            // Update average response time (exponential moving average)
            let response_ms = response_time.as_millis() as f64;
            if self.avg_response_time_ms == 0.0 {
                self.avg_response_time_ms = response_ms;
            } else {
                // Use alpha = 0.1 for smoother averaging
                self.avg_response_time_ms = 0.9 * self.avg_response_time_ms + 0.1 * response_ms;
            }
        }
    }

    /// Circuit breaker state for preventing cascade failures
    #[derive(Debug)]
    struct CircuitBreaker {
        error_count: u32,
        window_start: Instant,
        is_open: bool,
    }

    impl Default for CircuitBreaker {
        fn default() -> Self {
            Self {
                error_count: 0,
                window_start: Instant::now(),
                is_open: false,
            }
        }
    }

    impl CircuitBreaker {
        /// Record an error and check if circuit should open
        fn record_error(&mut self) -> bool {
            let now = Instant::now();

            // Reset window if expired
            if now.duration_since(self.window_start) > CIRCUIT_BREAKER_WINDOW {
                self.error_count = 0;
                self.window_start = now;
                self.is_open = false;
            }

            self.error_count += 1;

            if self.error_count >= CIRCUIT_BREAKER_THRESHOLD {
                self.is_open = true;
                warn!(
                    "Circuit breaker opened: {} errors in {}s window",
                    self.error_count,
                    CIRCUIT_BREAKER_WINDOW.as_secs()
                );
            }

            self.is_open
        }

        /// Check if circuit breaker allows operations
        fn is_open(&self) -> bool {
            // Auto-reset after window expires
            if Instant::now().duration_since(self.window_start) > CIRCUIT_BREAKER_WINDOW {
                return false;
            }
            self.is_open
        }
    }

    /// HID error recovery system with exponential backoff and circuit breaker
    pub struct HidErrorRecovery {
        /// Connection health tracking
        health: ConnectionHealth,
        /// Circuit breaker for cascade failure prevention
        circuit_breaker: CircuitBreaker,
        /// Last recovery attempt timestamp
        last_recovery: Option<Instant>,
        /// Number of recovery attempts for current issue
        recovery_attempts: u8,
    }

    impl Default for HidErrorRecovery {
        fn default() -> Self {
            Self::new()
        }
    }

    impl HidErrorRecovery {
        /// Create a new error recovery system
        pub fn new() -> Self {
            Self {
                health: ConnectionHealth::default(),
                circuit_breaker: CircuitBreaker::default(),
                last_recovery: None,
                recovery_attempts: 0,
            }
        }

        /// Get current connection health status
        pub fn health(&self) -> &ConnectionHealth {
            &self.health
        }

        /// Record a successful operation
        pub fn record_success(&mut self, response_time: Duration) {
            self.health.record_operation(true, response_time);
            self.recovery_attempts = 0; // Reset on success
        }

        /// Record a failed operation and determine error category
        pub fn record_failure(&mut self, error: &HidError, response_time: Duration) -> ErrorCategory {
            self.health.record_operation(false, response_time);

            let category = self.categorize_error(error);

            // Record in circuit breaker only for transient errors
            // (permanent errors and disconnections are handled differently)
            if category == ErrorCategory::Transient {
                self.circuit_breaker.record_error();
            }

            category
        }

        /// Attempt to recover from an error with exponential backoff
        pub async fn recover_from_error(&mut self, device: &HidDevice, error: &HidError) -> Result<()> {
            if self.circuit_breaker.is_open() {
                return Err(Error::DeviceCommunication(
                    HidReportError::CircuitBreakerOpen(CIRCUIT_BREAKER_THRESHOLD).to_string(),
                ));
            }

            if self.recovery_attempts >= MAX_RETRY_ATTEMPTS {
                return Err(Error::DeviceCommunication(
                    HidReportError::RecoveryFailed(self.recovery_attempts).to_string(),
                ));
            }

            let error_category = self.categorize_error(error);

            match error_category {
                ErrorCategory::Disconnected => {
                    debug!("Device disconnected, recovery not possible");
                    return Err(Error::DeviceCommunication(
                        HidReportError::DeviceDisconnected.to_string(),
                    ));
                }

                ErrorCategory::Permanent => {
                    debug!("Permanent error detected, attempting device reset");
                    self.attempt_device_reset(device).await?;
                }

                ErrorCategory::Transient => {
                    debug!("Transient error, using exponential backoff");
                    self.exponential_backoff().await;
                }
            }

            self.recovery_attempts += 1;
            self.last_recovery = Some(Instant::now());

            Ok(())
        }

        /// Categorize HID error for appropriate recovery strategy
        fn categorize_error(&self, error: &HidError) -> ErrorCategory {
            match error {
                HidError::HidApiError { message } => {
                    let msg = message.to_lowercase();
                    if msg.contains("no device") || msg.contains("disconnected") || msg.contains("not found") {
                        ErrorCategory::Disconnected
                    } else if msg.contains("timeout") || msg.contains("busy") || msg.contains("again") {
                        ErrorCategory::Transient
                    } else {
                        ErrorCategory::Permanent
                    }
                }
                HidError::HidApiErrorEmpty => ErrorCategory::Transient,
                HidError::InitializationError => ErrorCategory::Permanent,
                HidError::InvalidZeroSizeData => ErrorCategory::Permanent,
                HidError::IncompleteSendError { .. } => ErrorCategory::Transient,
                HidError::SetBlockingModeError { .. } => ErrorCategory::Permanent,
                HidError::FromWideCharError { .. } => ErrorCategory::Permanent,
                HidError::OpenHidDeviceWithDeviceInfoError { .. } => ErrorCategory::Disconnected,
                HidError::IoError { .. } => ErrorCategory::Transient,
            }
        }

        /// Apply exponential backoff delay
        async fn exponential_backoff(&self) {
            let delay_ms = std::cmp::min(
                BASE_BACKOFF_MS * 2_u64.pow(self.recovery_attempts as u32),
                MAX_BACKOFF_MS,
            );

            debug!(
                "Applying exponential backoff: {}ms (attempt {})",
                delay_ms,
                self.recovery_attempts + 1
            );
            tokio::time::sleep(Duration::from_millis(delay_ms)).await;
        }

        /// Attempt device reset by sending a harmless command
        async fn attempt_device_reset(&self, device: &HidDevice) -> Result<()> {
            debug!("Attempting device reset");

            // Send a minimal harmless report to test device responsiveness
            let reset_report = vec![0u8; 65]; // Empty report should be safe

            match device.write(&reset_report) {
                Ok(_) => {
                    debug!("Device reset successful");
                    Ok(())
                }
                Err(e) => {
                    warn!("Device reset failed: {}", e);
                    Err(Error::DeviceCommunication(format!("Reset failed: {}", e)))
                }
            }
        }

        /// Check if recovery should be attempted based on current state
        pub fn should_attempt_recovery(&self) -> bool {
            if self.circuit_breaker.is_open() {
                return false;
            }

            if self.recovery_attempts >= MAX_RETRY_ATTEMPTS {
                return false;
            }

            // Rate limit recovery attempts
            if let Some(last) = self.last_recovery
                && last.elapsed() < Duration::from_millis(BASE_BACKOFF_MS)
            {
                return false;
            }

            true
        }
    }

    /// HID report validator for ensuring report integrity
    pub struct ReportValidator;

    impl ReportValidator {
        /// Validate HID report before transmission
        pub fn validate_report(report: &[u8]) -> Result<()> {
            // Check minimum size (should be 65 bytes for SteelSeries devices)
            if report.is_empty() {
                return Err(Error::DeviceCommunication(
                    HidReportError::InvalidReport("Report cannot be empty".to_string()).to_string(),
                ));
            }

            // Check maximum size (prevent buffer overflows)
            if report.len() > 65 {
                return Err(Error::DeviceCommunication(
                    HidReportError::InvalidReport(format!("Report too large: {} bytes (max 65)", report.len()))
                        .to_string(),
                ));
            }

            // For SteelSeries devices, we expect exactly 65 bytes
            if report.len() != 65 {
                warn!("Unexpected report size: {} bytes (expected 65)", report.len());
            }

            // Basic validation for RGB commands (if applicable)
            if report.len() >= 2 {
                let command = report[1];
                match command {
                    0x21 => {
                        // RGB color command
                        if report.len() < 29 {
                            return Err(Error::DeviceCommunication(
                                HidReportError::InvalidReport("RGB command too short".to_string()).to_string(),
                            ));
                        }
                    }
                    _ => {
                        // Other commands are generally acceptable
                        debug!("Validating command: 0x{:02x}", command);
                    }
                }
            }

            Ok(())
        }

        /// Validate and potentially correct report format
        pub fn validate_and_correct(report: &mut Vec<u8>) -> Result<()> {
            // Ensure report is exactly 65 bytes for SteelSeries devices
            match report.len() {
                len if len < 65 => {
                    // Pad with zeros
                    report.resize(65, 0);
                    debug!("Padded report from {} to 65 bytes", len);
                }
                len if len > 65 => {
                    // Truncate to 65 bytes
                    report.truncate(65);
                    warn!("Truncated report from {} to 65 bytes", len);
                }
                65 => {
                    // Perfect size, no correction needed
                }
                _ => unreachable!(),
            }

            // Validate the corrected report
            Self::validate_report(report)
        }
    }

    /// High-level function to write HID report with automatic error recovery
    pub async fn write_report_with_recovery(
        device: &HidDevice,
        report: &[u8],
        recovery: &mut HidErrorRecovery,
    ) -> Result<()> {
        // Validate report first
        ReportValidator::validate_report(report)?;

        let start_time = Instant::now();

        loop {
            match device.write(report) {
                Ok(bytes_written) => {
                    let response_time = start_time.elapsed();
                    recovery.record_success(response_time);

                    debug!("HID write successful: {} bytes in {:?}", bytes_written, response_time);
                    return Ok(());
                }

                Err(hid_error) => {
                    let response_time = start_time.elapsed();
                    let error_category = recovery.record_failure(&hid_error, response_time);

                    warn!("HID write failed: {} (category: {:?})", hid_error, error_category);

                    if !recovery.should_attempt_recovery() {
                        error!("Recovery not possible, giving up");
                        return Err(Error::DeviceCommunication(format!("HID write failed: {}", hid_error)));
                    }

                    // Attempt recovery
                    match recovery.recover_from_error(device, &hid_error).await {
                        Ok(()) => {
                            debug!("Recovery successful, retrying write");
                            continue; // Retry the write
                        }
                        Err(recovery_error) => {
                            error!("Recovery failed: {}", recovery_error);
                            return Err(recovery_error);
                        }
                    }
                }
            }
        }
    }
}

// Re-export recovery types for convenience
pub use recovery::{
    ConnectionHealth, ErrorCategory, HidErrorRecovery, HidReportError, ReportValidator, write_report_with_recovery,
};

#[cfg(test)]
mod tests {
    use super::*;
    use recovery::*;

    #[test]
    fn volatile_profile_selector_matches_gg_without_an_onboard_upload() {
        let builder = HidReportBuilder::new(HidDeviceType::Keyboard);
        let mut buffer = [0xaa; KEYBOARD_REPORT_SIZE];
        let size = builder
            .build_report(ApexVolatileProfileCommand, &mut buffer)
            .expect("report");
        assert_eq!(size, 65);
        assert_eq!(&buffer[..3], &[0, 0x41, 1]);
        assert!(buffer[3..].iter().all(|byte| *byte == 0));
        let mut short = [0xaa; KEYBOARD_REPORT_SIZE - 1];
        assert!(builder.build_report(ApexVolatileProfileCommand, &mut short).is_err());
        assert!(short.iter().all(|byte| *byte == 0xaa));
        assert_eq!(
            CommandCode::from_report_byte(0x41),
            Some(CommandCode::ApexProfileVolatile)
        );
    }

    #[test]
    fn firmware_poll_carries_the_source_byte() {
        for (command, expected) in [
            (OnboardFirmwareVersionCommand::KEYBOARD, 0x00u8),
            (OnboardFirmwareVersionCommand::LED, 0x01),
        ] {
            let mut buffer = [0u8; ONBOARD_OUTPUT_REPORT_SIZE];
            let size = command
                .serialize(&mut buffer, HidDeviceType::Keyboard)
                .expect("firmware poll fits");
            assert_eq!(size, ONBOARD_OUTPUT_REPORT_SIZE);
            assert_eq!(buffer[0], 0x00, "report number 0, as the capture's wValue 0x0200");
            assert_eq!(&buffer[1..3], &[0x90, expected], "source {}", command.source);
            assert_eq!(command.command_code(), CommandCode::OnboardFirmwareVersion);
            assert!(
                buffer[3..].iter().all(|b| *b == 0),
                "the 64-byte data stage is zero padded like the capture's frames"
            );
        }
    }

    #[test]
    fn driver_mode_command_is_the_engine_open_and_close_frames() {
        for (mode, expected) in [(DriverModeState::Engaged, 0x01u8), (DriverModeState::Released, 0x00)] {
            let command = OnboardDriverModeCommand { mode };
            let mut buffer = [0u8; ONBOARD_OUTPUT_REPORT_SIZE];
            assert_eq!(
                command.serialize(&mut buffer, HidDeviceType::Keyboard).unwrap(),
                ONBOARD_OUTPUT_REPORT_SIZE
            );
            assert_eq!(buffer[0], 0x00, "report number 0, as the capture's wValue 0x0200");
            assert_eq!(&buffer[1..4], &[0x6c, 0x00, expected], "mode {mode:?}");
            assert_eq!(command.command_code(), CommandCode::OnboardDriverMode);
            assert!(buffer[4..].iter().all(|b| *b == 0), "zero padded data stage");
        }
    }

    #[test]
    fn load_profile_command_uses_the_1_based_profile_id() {
        let builder = HidReportBuilder::new(HidDeviceType::Keyboard);
        for slot in 0..ONBOARD_PROFILE_SLOT_COUNT {
            let command = OnboardProfileDeployCommand { profile: slot };
            let wire_id = slot.saturating_add(1);
            let mut buffer = [0u8; ONBOARD_OUTPUT_REPORT_SIZE];
            assert_eq!(
                builder.build_report(command, &mut buffer).unwrap(),
                ONBOARD_OUTPUT_REPORT_SIZE
            );
            assert_eq!(buffer[0], 0x00, "report number 0, as the capture's wValue 0x0200");
            assert_eq!(
                &buffer[1..3],
                &[0x89, wire_id],
                "slot {slot} goes out as profile {wire_id}"
            );
            assert!(buffer[3..].iter().all(|b| *b == 0), "zero padded data stage");
        }
        assert!(
            OnboardProfileDeployCommand {
                profile: ONBOARD_PROFILE_SLOT_COUNT
            }
            .validate()
            .is_err(),
            "the engine accepts five slots"
        );
    }

    /// The four write-side frames, byte for byte as the Apex 7 write capture shows them
    /// (GG write capture, device 8: the wire bytes there are the data stage, i.e. this
    /// crate's report buffer without its report number).
    #[test]
    fn the_write_frames_are_the_2026_10_20_capture_shape() {
        // The profile-file open: capture `88 00 01 02`, wValue 0x0200 wLength 64.
        let open = OnboardFileOpenCommand { fs_id: 0x0201 };
        let mut buffer = [0u8; ONBOARD_OUTPUT_REPORT_SIZE];
        assert_eq!(
            open.serialize(&mut buffer, HidDeviceType::Keyboard).unwrap(),
            ONBOARD_OUTPUT_REPORT_SIZE
        );
        assert_eq!(
            &buffer[..OnboardFileOpenCommand::FRAME_LEN + 1],
            &[0x00, 0x88, 0x00, 0x01, 0x02],
            "88 00 | file id 0x0201 little endian"
        );
        assert!(buffer[5..].iter().all(|b| *b == 0), "zero padded data stage");

        // The two buffer fills of one window: capture `03 00 00 …` (buffer 0) and
        // `03 00 00 …` (buffer 512), each 512 bytes, wValue 0x0300 wLength 642.
        let mut head = vec![0u8; 512];
        head[0] = 0x0b;
        head[2..10].copy_from_slice(b"Config 1");
        for (buffer_offset, expect_offset) in [(0u16, [0x00u8, 0x00]), (512, [0x00, 0x02])] {
            let write = OnboardBufferWriteCommand {
                buffer_offset,
                data: &head,
            };
            let mut feature = [0u8; ONBOARD_FEATURE_REPORT_SIZE];
            assert_eq!(
                write.serialize(&mut feature, HidDeviceType::Keyboard).unwrap(),
                ONBOARD_FEATURE_REPORT_SIZE,
                "the write goes in the 643-byte report (642 on the wire) the capture shows"
            );
            assert_eq!(feature[0], 0x00, "report number 0");
            assert_eq!(&feature[1..3], &[0x03, 0x00], "header 03 00, not the 2023 chunk header");
            assert_eq!(&feature[3..5], &expect_offset, "buffer offset {buffer_offset}");
            assert_eq!(&feature[5..7], &[0x00, 0x02], "size 512 little endian");
            assert_eq!(
                &feature[7..7 + head.len()],
                &head[..],
                "payload bytes start behind the header"
            );
            assert!(
                feature[7 + head.len()..].iter().all(|b| *b == 0),
                "the rest of the report is padding"
            );
        }

        // The push of window 0: capture `05 00 01 …`, wValue 0x0200 wLength 64.
        let push = OnboardPayloadPushCommand {
            fs_id: 0x0201,
            file_offset: 0,
            size: 1024,
        };
        let mut buffer = [0u8; ONBOARD_OUTPUT_REPORT_SIZE];
        assert_eq!(
            push.serialize(&mut buffer, HidDeviceType::Keyboard).unwrap(),
            ONBOARD_OUTPUT_REPORT_SIZE
        );
        assert_eq!(
            &buffer[1..OnboardPayloadPushCommand::FRAME_LEN + 2],
            &[0x05, 0x00, 0x01, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x04, 0x00],
            "capture 05 00 | file id u16 | file offset u32 | size u16, all little endian, behind the report number"
        );
        assert!(
            buffer[OnboardPayloadPushCommand::FRAME_LEN + 2..]
                .iter()
                .all(|b| *b == 0),
            "zero padded data stage"
        );

        // The commit: capture `eb 01 00 …`, wValue 0x0200 wLength 64 - an output report, slot 0 going
        // out as 1.
        let commit = OnboardFileCommitCommand { profile: 0 };
        let mut buffer = [0u8; ONBOARD_OUTPUT_REPORT_SIZE];
        assert_eq!(
            commit.serialize(&mut buffer, HidDeviceType::Keyboard).unwrap(),
            ONBOARD_OUTPUT_REPORT_SIZE
        );
        assert_eq!(&buffer[..3], &[0x00, 0xEB, 0x01], "eb | 1-based profile id");
        assert!(buffer[3..].iter().all(|b| *b == 0), "zero padded data stage");
    }

    #[test]
    fn write_frames_are_validated_before_they_reach_a_keyboard() {
        let big = vec![0u8; OnboardBufferWriteCommand::MAX_DATA_LEN + 1];
        assert!(
            OnboardBufferWriteCommand {
                buffer_offset: 0,
                data: &big,
            }
            .validate()
            .is_err(),
            "a write frame carries what one feature report holds"
        );
        assert!(
            OnboardBufferWriteCommand {
                buffer_offset: 0,
                data: &[],
            }
            .validate()
            .is_err(),
            "an empty write is not a frame the engine sends"
        );
        assert!(
            OnboardPayloadPushCommand {
                fs_id: 0,
                file_offset: 0,
                size: 1024,
            }
            .validate()
            .is_err(),
            "a push needs a file id"
        );
        assert!(
            OnboardPayloadPushCommand {
                fs_id: 0x0201,
                file_offset: 0,
                size: 1025,
            }
            .validate()
            .is_err(),
            "a push copies at most one resource buffer"
        );
        assert!(
            OnboardFileOpenCommand { fs_id: 0 }.validate().is_err(),
            "the write API opens a profile file id, never 0"
        );
        assert!(
            OnboardFileCommitCommand {
                profile: ONBOARD_PROFILE_SLOT_COUNT
            }
            .validate()
            .is_err(),
            "the engine commits five slots"
        );
    }

    #[test]
    fn pull_frame_matches_the_capture_layout() {
        let cmd = OnboardPayloadPullCommand {
            fs_id: 0x0201,
            file_offset: 4096,
            size: 1024,
        };
        let mut buffer = [0u8; ONBOARD_OUTPUT_REPORT_SIZE];
        assert_eq!(
            cmd.serialize(&mut buffer, HidDeviceType::Keyboard).unwrap(),
            ONBOARD_OUTPUT_REPORT_SIZE
        );
        assert_eq!(buffer[0], 0x00);
        assert_eq!(
            &buffer[1..OnboardPayloadPullCommand::FRAME_LEN + 1],
            [0x85, 0x00, 0x01, 0x02, 0x00, 0x10, 0x00, 0x00, 0x00, 0x04],
            "the capture's frame bytes, behind the report number"
        );
        assert!(buffer[11..].iter().all(|b| *b == 0));
        assert!(
            OnboardPayloadPullCommand {
                fs_id: 0x0201,
                file_offset: 0,
                size: 2048,
            }
            .validate()
            .is_err(),
            "a pull cannot exceed the resource buffer"
        );
    }

    #[test]
    fn onboard_reports_build_through_the_builder() {
        let builder = HidReportBuilder::new(HidDeviceType::Keyboard);
        let mut chain = [0u8; ONBOARD_OUTPUT_REPORT_SIZE];
        assert_eq!(
            builder
                .build_report(OnboardFirmwareVersionCommand::KEYBOARD, &mut chain)
                .unwrap(),
            ONBOARD_OUTPUT_REPORT_SIZE
        );
        let mut pull = [0u8; ONBOARD_OUTPUT_REPORT_SIZE];
        assert_eq!(
            builder
                .build_report(
                    OnboardPayloadPullCommand {
                        fs_id: 0x0201,
                        file_offset: 0,
                        size: 1024,
                    },
                    &mut pull
                )
                .unwrap(),
            ONBOARD_OUTPUT_REPORT_SIZE
        );
        let mut read = [0u8; ONBOARD_FEATURE_REPORT_SIZE];
        assert_eq!(
            builder
                .build_report(
                    OnboardBufferReadCommand {
                        buffer_offset: 512,
                        size: 512,
                    },
                    &mut read
                )
                .unwrap(),
            ONBOARD_FEATURE_REPORT_SIZE
        );
        for buffer in [&chain[..], &pull[..], &read[..]] {
            assert_eq!(buffer[0], 0x00, "report number 0 is byte 0 of every buffer");
        }
        assert!(
            builder
                .build_report(
                    OnboardPayloadPullCommand {
                        fs_id: 0x0201,
                        file_offset: 0,
                        size: 4096,
                    },
                    &mut pull
                )
                .is_err(),
            "the builder rejects an invalid pull before anything is sent"
        );
    }

    #[test]
    fn read_frame_matches_the_capture_layout() {
        let cmd = OnboardBufferReadCommand {
            buffer_offset: 512,
            size: 512,
        };
        let mut buffer = [0u8; ONBOARD_FEATURE_REPORT_SIZE];
        assert_eq!(
            cmd.serialize(&mut buffer, HidDeviceType::Keyboard).unwrap(),
            ONBOARD_FEATURE_REPORT_SIZE
        );
        assert_eq!(
            &buffer[1..OnboardBufferReadCommand::FRAME_LEN + 1],
            [0x83, 0x00, 0x00, 0x02, 0x00, 0x02]
        );
        assert_eq!(
            OnboardBufferReadCommand {
                buffer_offset: 0,
                size: 2,
            }
            .serialize(&mut buffer, HidDeviceType::Keyboard)
            .unwrap(),
            ONBOARD_FEATURE_REPORT_SIZE
        );
        assert_eq!(
            &buffer[1..OnboardBufferReadCommand::FRAME_LEN + 1],
            [0x83, 0x00, 0x00, 0x00, 0x02, 0x00]
        );
        let mut buffer = [0u8; ONBOARD_FEATURE_REPORT_SIZE];
        assert_eq!(
            cmd.serialize(&mut buffer, HidDeviceType::Keyboard).unwrap(),
            ONBOARD_FEATURE_REPORT_SIZE
        );
        assert_eq!(buffer[0], 0x00, "report number 0, as the capture's wValue 0x0300");
        assert!(buffer[7..].iter().all(|b| *b == 0));
        assert!(
            OnboardBufferReadCommand {
                buffer_offset: 0,
                size: 1024,
            }
            .validate()
            .is_err(),
            "a read cannot ask for more than one reply report carries"
        );
        let mut small = [0u8; 64];
        assert!(
            cmd.serialize(&mut small, HidDeviceType::Keyboard).is_err(),
            "the feature report needs its full buffer"
        );
    }

    #[test]
    fn read_back_length_and_its_ceiling_match_the_reply_the_kernel_hands_us() {
        // Read side: the buffer length goes to the device verbatim (HIDIOCGFEATURE), so the ask equals the
        // capture's GET wLength. Write side: the kernel strips the report number, so the 643-byte buffer of
        // ONBOARD_FEATURE_REPORT_SIZE goes out as wLength 642. The asymmetry is the kernel's, and the
        // measured lengths are the anchor: 642 answers, 643 never completes
        assert_eq!(ONBOARD_READ_WIRE_BYTES, 642, "the capture's GET wLength and our ask");
        assert_eq!(
            ONBOARD_FEATURE_REPORT_SIZE,
            ONBOARD_READ_WIRE_BYTES + 1,
            "the write buffer carries a report-number byte the wire does not"
        );
        assert_eq!(
            ONBOARD_MAX_READ_LEN, 636,
            "642 reply bytes minus the report-ID byte and the 5-byte header"
        );
        assert!(
            OnboardBufferReadCommand {
                buffer_offset: 0,
                size: 636,
            }
            .validate()
            .is_ok(),
            "the largest payload a header-echoing reply can carry is accepted"
        );
        assert!(
            OnboardBufferReadCommand {
                buffer_offset: 0,
                size: 637,
            }
            .validate()
            .is_err(),
            "one byte more would not fit behind the header in the reply the kernel delivers"
        );
    }

    #[test]
    fn test_rgb_zone_command_validation() {
        // Valid command
        let cmd = RgbZoneCommand::new_single_color(Color::RED, 5);
        assert!(cmd.validate().is_ok());

        // Empty colors should fail
        let cmd = RgbZoneCommand {
            colors: vec![].into(),
            zone_selector: 0xFF,
        };
        assert!(cmd.validate().is_err());

        // Too many colors should fail
        let cmd = RgbZoneCommand {
            colors: vec![Color::RED; MAX_RGB_ZONES + 1].into(),
            zone_selector: 0xFF,
        };
        assert!(cmd.validate().is_err());
    }

    #[test]
    fn test_brightness_command_validation() {
        // Valid brightness
        let cmd = BrightnessCommand::new(50);
        assert_eq!(cmd.brightness, 50);
        assert!(cmd.validate().is_ok());

        // Auto-clamping
        let cmd = BrightnessCommand::new(150);
        assert_eq!(cmd.brightness, 100);

        // Manual validation should fail for over 100
        let cmd = BrightnessCommand { brightness: 150 };
        assert!(cmd.validate().is_err());
    }

    #[test]
    fn test_keyboard_report_serialization() {
        let builder = HidReportBuilder::new(HidDeviceType::Keyboard);
        let mut buffer = [0u8; KEYBOARD_REPORT_SIZE];

        // RGB command
        let rgb_cmd = RgbZoneCommand::new_single_color(Color::RED, 1);
        let size = builder.build_report(rgb_cmd, &mut buffer).unwrap();
        assert_eq!(size, KEYBOARD_REPORT_SIZE);
        assert_eq!(buffer[0], 0x00); // Report ID
        assert_eq!(buffer[1], 0x21); // RGB command
        assert_eq!(buffer[2], 0xFF); // Zone selector
        assert_eq!(buffer[3], 255); // Red
        assert_eq!(buffer[4], 0); // Green
        assert_eq!(buffer[5], 0); // Blue

        // Brightness command
        let brightness_cmd = BrightnessCommand::new(75);
        let size = builder.build_report(brightness_cmd, &mut buffer).unwrap();
        assert_eq!(size, KEYBOARD_REPORT_SIZE);
        assert_eq!(buffer[0], 0x00); // Report ID
        assert_eq!(buffer[1], 0x22); // Brightness command
        assert_eq!(buffer[2], 75); // Brightness value

        // Apply command
        let apply_cmd = ApplyCommand;
        let size = builder.build_report(apply_cmd, &mut buffer).unwrap();
        assert_eq!(size, KEYBOARD_REPORT_SIZE);
        assert_eq!(buffer[0], 0x00); // Report ID
        assert_eq!(buffer[1], 0x09); // Apply command
    }

    #[test]
    fn test_headset_report_serialization() {
        let builder = HidReportBuilder::new(HidDeviceType::Headset);
        let mut buffer = [0u8; HEADSET_REPORT_SIZE];

        // RGB command
        let rgb_cmd = RgbZoneCommand::new_single_color(Color::BLUE, 1);
        let size = builder.build_report(rgb_cmd, &mut buffer).unwrap();
        assert_eq!(size, HEADSET_REPORT_SIZE);
        assert_eq!(buffer[0], 0x21); // RGB command (no report ID)
        assert_eq!(buffer[1], 0xFF); // Zone selector
        assert_eq!(buffer[2], 0); // Red
        assert_eq!(buffer[3], 0); // Green
        assert_eq!(buffer[4], 255); // Blue
    }

    #[test]
    fn test_command_code_parsing() {
        let builder = HidReportBuilder::new(HidDeviceType::Keyboard);

        let rgb_data = vec![0x00, 0x21, 0xFF, 255, 0, 0]; // RGB command
        assert_eq!(builder.parse_command_code(&rgb_data), Some(CommandCode::RgbControl));

        let brightness_data = vec![0x00, 0x22, 50]; // Brightness command
        assert_eq!(
            builder.parse_command_code(&brightness_data),
            Some(CommandCode::Brightness)
        );

        let apply_data = vec![0x00, 0x09]; // Apply command
        assert_eq!(builder.parse_command_code(&apply_data), Some(CommandCode::Apply));

        let unknown_data = vec![0x00, 0xFF]; // No command in this crate parses as 0xFF
        assert_eq!(builder.parse_command_code(&unknown_data), None);

        let perkey_data = vec![0x00, 0x2A, 0x00, 0x01]; // Per-key command
        assert_eq!(builder.parse_command_code(&perkey_data), Some(CommandCode::PerKeyRgb));
    }

    #[test]
    fn test_report_validation() {
        let builder = HidReportBuilder::new(HidDeviceType::Keyboard);

        // Valid report
        let valid_data = vec![0u8; KEYBOARD_REPORT_SIZE];
        assert!(builder.validate_report(&valid_data).is_ok());

        // Invalid size
        let invalid_data = vec![0u8; 32];
        assert!(builder.validate_report(&invalid_data).is_err());
    }

    #[test]
    fn test_per_key_rgb_command() {
        // Test single key command
        let addr = KeyAddress::new(0x04); // HID code for 'a' key
        let color = Color::RED;
        let cmd = PerKeyRgbCommand::single_key(addr, color);

        assert_eq!(cmd.key_count(), 1);
        assert_eq!(cmd.get_key_color(addr), Some(color));
        assert!(!cmd.is_empty());
        assert_eq!(cmd.addressing_mode, PerKeyAddressingMode::HidCode);

        // Test validation
        assert!(cmd.validate().is_ok());

        // Test serialization
        let builder = HidReportBuilder::new(HidDeviceType::Keyboard);
        let mut buffer = [0u8; KEYBOARD_REPORT_SIZE];
        let size = builder.build_report(cmd, &mut buffer).unwrap();
        assert_eq!(size, KEYBOARD_REPORT_SIZE);
        assert_eq!(buffer[0], 0x00); // Report ID
        assert_eq!(buffer[1], 0x23); // Per-key RGB command
        assert_eq!(buffer[2], 0x01); // Key count
        assert_eq!(buffer[3], 0x04); // HID code
        assert_eq!(buffer[4], 255); // Red
        assert_eq!(buffer[5], 0); // Green
        assert_eq!(buffer[6], 0); // Blue
    }

    #[test]
    fn test_per_key_rgb_builder() {
        let mut builder = PerKeyRgbBuilder::new(PerKeyAddressingMode::HidCode);

        // Initially empty
        assert!(builder.is_empty());
        assert_eq!(builder.key_count(), 0);

        // Add keys
        builder.add_key_matrix(KeyAddress::new(0x04), Color::RED);
        builder.add_key_matrix(KeyAddress::new(0x05), Color::GREEN);
        builder.add_key_matrix(KeyAddress::new(0x06), Color::BLUE);

        assert_eq!(builder.key_count(), 3);
        assert!(!builder.is_empty());

        // Add batch
        let addresses = vec![KeyAddress::new(0x07), KeyAddress::new(0x08), KeyAddress::new(0x09)];
        builder.add_keys_batch(&addresses, Color::WHITE);
        assert_eq!(builder.key_count(), 6);

        // Set region (start_hid, count, color)
        builder.set_region(0x10, 4, Color::CYAN);
        assert!(builder.key_count() >= 6); // At least original + region keys

        // Build final command
        let cmd = builder.build();
        assert!(cmd.key_count() >= 6);
        assert_eq!(cmd.addressing_mode, PerKeyAddressingMode::HidCode);
        assert!(cmd.validate().is_ok());
    }

    #[test]
    fn test_apex_8zone_brightness_report() {
        assert_eq!(Apex8ZoneBrightnessCommand::from_percent(0).level, 0x00);
        assert_eq!(Apex8ZoneBrightnessCommand::from_percent(50).level, 0x08);
        assert_eq!(Apex8ZoneBrightnessCommand::from_percent(100).level, 0x10);
        assert_eq!(Apex8ZoneBrightnessCommand::from_percent(255).level, 0x10);

        let builder = HidReportBuilder::new(HidDeviceType::Keyboard);
        let mut buffer = [0xAAu8; KEYBOARD_REPORT_SIZE];
        let size = builder
            .build_report(Apex8ZoneBrightnessCommand::from_percent(50), &mut buffer)
            .unwrap();
        assert_eq!(size, KEYBOARD_REPORT_SIZE);
        assert_eq!(&buffer[..3], &[0x00, 0x23, 0x08]);
        assert!(buffer[3..].iter().all(|&b| b == 0));

        assert!(Apex8ZoneBrightnessCommand { level: 0x11 }.validate().is_err());
    }

    #[test]
    fn test_per_key_rgb_validation() {
        // Empty command should fail
        let empty_cmd = PerKeyRgbCommand::new(PerKeyAddressingMode::HidCode);
        assert!(empty_cmd.validate().is_err());

        // Valid command should pass (HID code 0x04 = 'a' key)
        let mut valid_cmd = PerKeyRgbCommand::new(PerKeyAddressingMode::HidCode);
        valid_cmd.set_key_color(KeyAddress::new(0x04), Color::RED);
        assert!(valid_cmd.validate().is_ok());

        // Too many keys should fail
        let mut oversize_cmd = PerKeyRgbCommand::new(PerKeyAddressingMode::HidCode);
        for i in 0..20 {
            // 20 keys * 5 bytes = 100 bytes > 64 byte limit
            oversize_cmd.set_key_color(KeyAddress::new(i + 0x04), Color::RED);
        }
        assert!(oversize_cmd.validate().is_err());
    }

    #[test]
    #[allow(deprecated)]
    fn test_per_key_addressing_modes() {
        // Matrix and Logical are deprecated variants that still exist
        // but are separate from HidCode
        let matrix_mode = PerKeyAddressingMode::Matrix;
        let logical_mode = PerKeyAddressingMode::Logical;
        let hid_mode = PerKeyAddressingMode::HidCode;

        // All modes should be different (deprecated variants are separate)
        assert_ne!(matrix_mode, hid_mode);
        assert_ne!(logical_mode, hid_mode);
        assert_ne!(matrix_mode, logical_mode);

        // Commands created with deprecated modes are converted to HidCode
        // (the deprecated modes are no longer supported)
        let cmd_matrix = PerKeyRgbCommand::new(matrix_mode);
        let cmd_logical = PerKeyRgbCommand::new(logical_mode);

        // The addressing mode is always HidCode regardless of input
        assert_eq!(cmd_matrix.addressing_mode, hid_mode);
        assert_eq!(cmd_logical.addressing_mode, hid_mode);
    }

    #[test]
    fn test_per_key_rgb_manipulation() {
        let mut cmd = PerKeyRgbCommand::new(PerKeyAddressingMode::HidCode);
        let addr1 = KeyAddress::new(0x04); // HID code for 'a'
        let addr2 = KeyAddress::new(0x05); // HID code for 'b'

        // Add keys
        cmd.set_key_color(addr1, Color::RED);
        cmd.set_key_color(addr2, Color::GREEN);
        assert_eq!(cmd.key_count(), 2);

        // Check colors
        assert_eq!(cmd.get_key_color(addr1), Some(Color::RED));
        assert_eq!(cmd.get_key_color(addr2), Some(Color::GREEN));

        // Remove key
        cmd.remove_key(addr1);
        assert_eq!(cmd.key_count(), 1);
        assert_eq!(cmd.get_key_color(addr1), None);
        assert_eq!(cmd.get_key_color(addr2), Some(Color::GREEN));

        // Get addresses
        let addresses = cmd.get_addresses();
        assert_eq!(addresses.len(), 1);
        assert!(addresses.contains(&addr2));
    }

    // Tests for HID error recovery system
    #[test]
    fn test_hid_connection_health_tracking() {
        use std::time::Duration;

        let mut health = ConnectionHealth::default();
        assert!(health.is_healthy());
        assert_eq!(health.consecutive_failures, 0);

        // Record successful operations
        health.record_operation(true, Duration::from_millis(10));
        assert!(health.is_healthy());
        assert_eq!(health.success_rate, 1.0);

        // Record some failures
        health.record_operation(false, Duration::from_millis(50));
        health.record_operation(false, Duration::from_millis(50));

        assert_eq!(health.consecutive_failures, 2);
        assert_eq!(health.success_rate, 1.0 / 3.0);
        assert!(!health.is_healthy()); // Not healthy due to low success rate (33%)

        // More failures should trigger unhealthy state
        health.record_operation(false, Duration::from_millis(50));
        health.record_operation(false, Duration::from_millis(50));

        assert_eq!(health.consecutive_failures, 4);
        assert!(!health.is_healthy()); // Now unhealthy
        assert!(health.needs_recovery()); // Needs recovery
    }

    #[test]
    fn test_hid_report_validation() {
        // Valid report
        let valid_report = vec![0u8; 65];
        assert!(ReportValidator::validate_report(&valid_report).is_ok());

        // Empty report
        let empty_report = vec![];
        assert!(ReportValidator::validate_report(&empty_report).is_err());

        // Too large report
        let large_report = vec![0u8; 100];
        assert!(ReportValidator::validate_report(&large_report).is_err());

        // RGB command validation
        let mut rgb_report = vec![0u8; 65];
        rgb_report[1] = 0x21; // RGB command
        assert!(ReportValidator::validate_report(&rgb_report).is_ok());
    }

    #[test]
    fn test_hid_report_correction() {
        // Test padding
        let mut short_report = vec![0u8; 30];
        assert!(ReportValidator::validate_and_correct(&mut short_report).is_ok());
        assert_eq!(short_report.len(), 65);

        // Test truncation
        let mut long_report = vec![0u8; 100];
        assert!(ReportValidator::validate_and_correct(&mut long_report).is_ok());
        assert_eq!(long_report.len(), 65);
    }

    #[test]
    fn test_actuation_command_creation() {
        // Test creation from value
        let cmd = ActuationCommand::new(4);
        assert_eq!(cmd.actuation_point, 4);
        assert_eq!(cmd.to_mm(), 0.4);

        // Test creation from mm
        let cmd = ActuationCommand::from_mm(0.4);
        assert_eq!(cmd.actuation_point, 4);
        assert_eq!(cmd.to_mm(), 0.4);

        // Test creation with rounding
        let cmd = ActuationCommand::from_mm(0.37);
        assert_eq!(cmd.actuation_point, 4); // Rounded to nearest 0.1mm

        // Test clamping
        let cmd = ActuationCommand::from_mm(5.0);
        assert_eq!(cmd.actuation_point, 40); // Clamped to max 4.0mm (40 in 0.1mm units)
    }

    #[test]
    fn test_actuation_command_validation() {
        // Valid values
        let cmd = ActuationCommand::new(1);
        assert!(cmd.validate().is_ok());

        let cmd = ActuationCommand::new(40);
        assert!(cmd.validate().is_ok());

        // Invalid: zero
        let cmd = ActuationCommand::new(0);
        assert!(cmd.validate().is_err());

        // Invalid: too high
        let cmd = ActuationCommand::new(41);
        assert!(cmd.validate().is_err());
    }

    #[test]
    fn test_actuation_command_serialization() {
        let builder = HidReportBuilder::new(HidDeviceType::Keyboard);
        let mut buffer = [0u8; KEYBOARD_REPORT_SIZE];

        // Test valid command serialization
        let cmd = ActuationCommand::new(20);
        let size = builder.build_report(cmd, &mut buffer).unwrap();

        assert_eq!(size, KEYBOARD_REPORT_SIZE);
        assert_eq!(buffer[0], 0x00); // Report ID
        assert_eq!(buffer[1], 0x2D); // Actuation command
        assert_eq!(buffer[2], 20); // Actuation value

        // Test headset serialization
        let builder = HidReportBuilder::new(HidDeviceType::Headset);
        let mut buffer = [0u8; HEADSET_REPORT_SIZE];
        let cmd = ActuationCommand::new(15);
        let size = builder.build_report(cmd, &mut buffer).unwrap();
        assert_eq!(size, HEADSET_REPORT_SIZE);
        assert_eq!(buffer[0], 0x2D); // Actuation command (no report ID)
        assert_eq!(buffer[1], 15); // Actuation value
    }

    #[test]
    fn test_actuation_command_parsing() {
        let builder = HidReportBuilder::new(HidDeviceType::Keyboard);

        // Test parsing actuation command from data
        let actuation_data = vec![0x00, 0x2D, 25, 0, 0]; // Actuation command
        assert_eq!(
            builder.parse_command_code(&actuation_data),
            Some(CommandCode::ActuationControl)
        );
    }

    #[test]
    fn direct_frame_layout_and_padding() {
        let entries = [(0x04, Color::new(1, 2, 3)), (0x05, Color::new(4, 5, 6))];
        let command = DirectFrameCommand {
            packet: CommandCode::ApexGen1Direct,
            report_len: 643,
            entries: &entries,
        };
        let mut buffer = [0xAAu8; 700];
        let size = command.serialize(&mut buffer, HidDeviceType::Keyboard).unwrap();

        assert_eq!(size, 643);
        assert_eq!(&buffer[..11], &[0x00, 0x3A, 2, 0x04, 1, 2, 3, 0x05, 4, 5, 6]);
        assert!(buffer[11..643].iter().all(|&b| b == 0));
        assert_eq!(buffer[643], 0xAA, "bytes past the report are untouched");
    }

    #[test]
    fn direct_frame_rejects_bad_packet_id_and_overflow() {
        let entries = [(0x04, Color::RED); 4];
        let mut buffer = [0u8; 645];
        let wrong_packet = DirectFrameCommand {
            packet: CommandCode::Apply,
            report_len: 643,
            entries: &entries,
        };
        assert!(wrong_packet.serialize(&mut buffer, HidDeviceType::Keyboard).is_err());

        let too_small = DirectFrameCommand {
            packet: CommandCode::Apex2023Direct,
            report_len: 18, // header 3 + 4 entries * 4 = 19 bytes needed
            entries: &entries,
        };
        assert!(too_small.serialize(&mut buffer, HidDeviceType::Keyboard).is_err());

        let short_buffer = DirectFrameCommand {
            packet: CommandCode::Apex2023Direct,
            report_len: 645,
            entries: &entries,
        };
        assert!(
            short_buffer
                .serialize(&mut buffer[..100], HidDeviceType::Keyboard)
                .is_err()
        );
    }

    #[test]
    fn direct_init_is_4b_feature_report() {
        let mut buffer = [0xAAu8; 643];
        let size = DirectInitCommand
            .serialize(&mut buffer, HidDeviceType::Keyboard)
            .unwrap();

        assert_eq!(size, 643);
        assert_eq!(&buffer[..2], &[0x00, 0x4B]);
        assert!(buffer[2..].iter().all(|&b| b == 0));
    }

    #[test]
    fn direct_frame_fits_the_513_byte_apex_9_report() {
        let entries = [(0x04, Color::new(9, 8, 7)); 112];
        let command = DirectFrameCommand {
            packet: CommandCode::Apex2023Direct,
            report_len: 513,
            entries: &entries,
        };
        let mut buffer = [0u8; 513];
        assert_eq!(command.serialize(&mut buffer, HidDeviceType::Keyboard).unwrap(), 513);
        assert_eq!(&buffer[..7], &[0x00, 0x40, 0x70, 0x04, 9, 8, 7]);
        assert!(buffer[3 + 112 * 4..].iter().all(|&b| b == 0));
    }

    fn m750_report(command: &dyn HidCommand) -> Vec<u8> {
        let mut buffer = vec![0xAAu8; APEX_M_REPORT_SIZE + 4];
        let size = command.serialize(&mut buffer, HidDeviceType::Keyboard).unwrap();
        assert_eq!(size, APEX_M_REPORT_SIZE);
        assert!(
            buffer[APEX_M_REPORT_SIZE..].iter().all(|&b| b == 0xAA),
            "bytes past the report are untouched"
        );
        buffer.truncate(APEX_M_REPORT_SIZE);
        buffer
    }

    #[test]
    fn apex_m750_enable_reports_set_only_their_bytes() {
        let expected: [(ApexMEnableStep, &[(usize, u8)]); 3] = [
            (ApexMEnableStep::First, &[(4, 0x01), (6, 0x85)]),
            (ApexMEnableStep::Second, &[(4, 0x03), (5, 0x01), (7, 0xFF)]),
            (ApexMEnableStep::Third, &[(4, 0x01), (6, 0x85), (7, 0xFF)]),
        ];
        assert_eq!(
            ApexMEnableStep::ALL,
            [ApexMEnableStep::First, ApexMEnableStep::Second, ApexMEnableStep::Third]
        );
        for (step, set) in expected {
            let report = m750_report(&ApexMEnableCommand { step });
            for (i, &byte) in report.iter().enumerate() {
                let want = set.iter().find(|(at, _)| *at == i).map_or(0, |(_, value)| *value);
                assert_eq!(byte, want, "{step:?} byte {i}");
            }
        }
    }

    #[test]
    fn apex_m750_direct_frame_header_slots_and_padding() {
        let mut slots = [Color::new(1, 2, 3); APEX_M_SLOT_COUNT];
        slots[APEX_M_SLOT_COUNT - 1] = Color::new(4, 5, 6);
        let report = m750_report(&ApexMDirectCommand { slots: &slots });

        assert_eq!(&report[..9], &[0x00, 0x00, 0x00, 0x01, 0x8E, 0x01, 0x03, 0x06, 0x16]);
        assert_eq!(&report[9..15], &[1, 2, 3, 1, 2, 3]);
        let last = 9 + (APEX_M_SLOT_COUNT - 1) * 3;
        assert_eq!(&report[last..last + 3], &[4, 5, 6]);
        assert!(report[last + 3..].iter().all(|&b| b == 0));
        assert_eq!(report.len() - (last + 3), 513 - 9 - 132 * 3);
    }

    #[test]
    fn apex_m750_direct_frame_rejects_wrong_slot_count_and_short_buffer() {
        let mut buffer = [0u8; APEX_M_REPORT_SIZE];
        let few = [Color::RED; APEX_M_SLOT_COUNT - 1];
        assert!(
            ApexMDirectCommand { slots: &few }
                .serialize(&mut buffer, HidDeviceType::Keyboard)
                .is_err()
        );

        let slots = [Color::RED; APEX_M_SLOT_COUNT];
        let frame = ApexMDirectCommand { slots: &slots };
        assert!(frame.serialize(&mut buffer[..512], HidDeviceType::Keyboard).is_err());
        let enable = ApexMEnableCommand {
            step: ApexMEnableStep::First,
        };
        assert!(enable.serialize(&mut buffer[..512], HidDeviceType::Keyboard).is_err());
    }

    #[test]
    fn direct_packet_ids_are_known_command_codes() {
        for (byte, code) in [
            (0x40, CommandCode::Apex2023Direct),
            (0x61, CommandCode::Apex2023DirectWireless),
            (0x3A, CommandCode::ApexGen1Direct),
            (0x4B, CommandCode::Apex2023Init),
        ] {
            assert_eq!(CommandCode::from_report_byte(byte), Some(code));
            assert_eq!(code as u8, byte);
        }
    }

    #[test]
    fn tag_only_m750_codes_are_not_parsed_from_report_bytes() {
        // Bytes 4 and 5 of the M750 headers, not command bytes at offset 1: parsing them would misread
        // unrelated reports.
        assert_eq!(CommandCode::from_report_byte(0x8E), None);
        assert_eq!(CommandCode::from_report_byte(0x01), None);
    }

    fn headset_report(command: &dyn HidCommand) -> Vec<u8> {
        let mut buffer = vec![0xAAu8; HEADSET_REPORT_SIZE + 4];
        let size = command.serialize(&mut buffer, HidDeviceType::Headset).unwrap();
        assert_eq!(size, HEADSET_REPORT_SIZE);
        assert!(
            buffer[HEADSET_REPORT_SIZE..].iter().all(|&b| b == 0xAA),
            "bytes past the report are untouched"
        );
        buffer.truncate(HEADSET_REPORT_SIZE);
        buffer
    }

    #[test]
    fn headset_setting_frames_are_64_byte_zero_padded() {
        for (code, value, opcode) in [
            (CommandCode::HeadsetSidetone, 0, 0x39),
            (CommandCode::HeadsetSidetone, 3, 0x39),
            (CommandCode::HeadsetMicVolume, 7, 0x37),
            (CommandCode::HeadsetAutoOff, 0, 0xA3),
            (CommandCode::HeadsetAutoOff, 255, 0xA3),
        ] {
            let report = headset_report(&HeadsetSettingCommand {
                report_id: 0,
                code,
                value,
            });
            assert_eq!(&report[..3], &[0x00, opcode, value]);
            assert!(report[3..].iter().all(|&b| b == 0));
        }
    }

    #[test]
    fn headset_setting_rejects_out_of_range_and_foreign_codes() {
        let mut buffer = [0u8; HEADSET_REPORT_SIZE];
        for (code, value) in [
            (CommandCode::HeadsetSidetone, 11),
            (CommandCode::HeadsetMicVolume, 16),
            (CommandCode::Apply, 0),
            (CommandCode::HeadsetStatus, 0),
        ] {
            let command = HeadsetSettingCommand {
                report_id: 0,
                code,
                value,
            };
            assert!(command.serialize(&mut buffer, HidDeviceType::Headset).is_err());
        }
        let valid = HeadsetSettingCommand {
            report_id: 0,
            code: CommandCode::HeadsetSidetone,
            value: 1,
        };
        assert!(valid.serialize(&mut buffer[..10], HidDeviceType::Headset).is_err());
    }

    #[test]
    fn nova_pro_frames_carry_report_id_6() {
        let report = headset_report(&HeadsetSettingCommand {
            report_id: 6,
            code: CommandCode::HeadsetMicVolume,
            value: 10,
        });
        assert_eq!(&report[..3], &[0x06, 0x37, 10]);
        let report = headset_report(&HeadsetBatteryQueryCommand { report_id: 6 });
        assert_eq!(&report[..2], &[0x06, 0xB7]);
        assert!(report[2..].iter().all(|&b| b == 0));
    }

    #[test]
    fn headset_status_query_is_00_b0_padded() {
        let report = headset_report(&HeadsetStatusQueryCommand);
        assert_eq!(&report[..2], &[0x00, 0xB0]);
        assert!(report[2..].iter().all(|&b| b == 0));
        let mut short = [0u8; 8];
        assert!(
            HeadsetStatusQueryCommand
                .serialize(&mut short, HidDeviceType::Headset)
                .is_err()
        );
    }

    #[test]
    fn headset_opcodes_are_known_command_codes() {
        for (byte, code) in [
            (0x39, CommandCode::HeadsetSidetone),
            (0x37, CommandCode::HeadsetMicVolume),
            (0xA3, CommandCode::HeadsetAutoOff),
            (0xB0, CommandCode::HeadsetStatus),
            (0xB7, CommandCode::HeadsetProBattery),
        ] {
            assert_eq!(CommandCode::from_report_byte(byte), Some(code));
            assert_eq!(code as u8, byte);
            assert!(code.to_string().ends_with("_EXPERIMENTAL"));
        }
    }

    fn mouse_report(command: &dyn HidCommand) -> Vec<u8> {
        let mut buffer = vec![0xAAu8; MOUSE_REPORT_BUFFER_SIZE];
        let size = command.serialize(&mut buffer, HidDeviceType::Mouse).unwrap();
        assert!(
            buffer[size..].iter().all(|&b| b == 0xAA),
            "bytes past the report are untouched"
        );
        buffer.truncate(size);
        buffer
    }

    #[test]
    fn mouse_reports_are_unpadded_and_start_with_the_report_id() {
        assert_eq!(
            mouse_report(&MousePollRateCommand { dongle: false, code: 2 }),
            [0x00, 0x2B, 0x02]
        );
        assert_eq!(mouse_report(&MouseBatteryQueryCommand { dongle: false }), [0x00, 0x92]);
        let dpi = MouseDpiCommand {
            opcode: MouseDpiCommand::OPCODE,
            dongle: false,
            selected: 0,
            code: 0x0168,
            wide: true,
            per_axis: false,
        };
        assert_eq!(mouse_report(&dpi), [0x00, 0x2D, 0x01, 0x00, 0x68, 0x01]);
        let color = MouseColorCommand {
            layout: MouseColorLayout::Mask16,
            dongle: true,
            zone: 9,
            color: Color::new(1, 2, 3),
        };
        let report = mouse_report(&color);
        assert_eq!(report.len(), 34);
        assert_eq!(report[..4], [0x00, 0x61, 0x00, 0x02]);
        assert_eq!(report[31..], [1, 2, 3]);
        assert!(HidDeviceType::Mouse.includes_report_id());
    }

    #[test]
    fn mouse_commands_reject_bad_arguments_and_small_buffers() {
        let mut buffer = [0u8; MOUSE_REPORT_BUFFER_SIZE];
        let poll = MousePollRateCommand { dongle: false, code: 5 };
        assert!(poll.serialize(&mut buffer, HidDeviceType::Mouse).is_err());
        for opcode in [0x11, 0x2B, 0x00] {
            let dpi = MouseDpiCommand {
                opcode,
                dongle: false,
                selected: 0,
                code: 1,
                wide: false,
                per_axis: false,
            };
            assert!(
                dpi.serialize(&mut buffer, HidDeviceType::Mouse).is_err(),
                "{opcode:#04x}"
            );
        }
        let narrow = MouseDpiCommand {
            opcode: MouseDpiCommand::OPCODE,
            dongle: false,
            selected: 0,
            code: 0x100,
            wide: false,
            per_axis: false,
        };
        assert!(narrow.serialize(&mut buffer, HidDeviceType::Mouse).is_err());
        for (layout, zone) in [
            (MouseColorLayout::Mask8, 8),
            (MouseColorLayout::Mask16, 16),
            (MouseColorLayout::Single, 1),
        ] {
            let color = MouseColorCommand {
                layout,
                dongle: false,
                zone,
                color: Color::BLACK,
            };
            assert!(color.serialize(&mut buffer, HidDeviceType::Mouse).is_err());
        }
        assert!(
            MouseBatteryQueryCommand { dongle: false }
                .serialize(&mut buffer[..1], HidDeviceType::Mouse)
                .is_err()
        );
        let last_zone = MouseColorCommand {
            layout: MouseColorLayout::Mask16,
            dongle: false,
            zone: 15,
            color: Color::BLACK,
        };
        assert!(last_zone.serialize(&mut buffer[..20], HidDeviceType::Mouse).is_err());
        assert!(last_zone.serialize(&mut buffer, HidDeviceType::Mouse).is_ok());
    }

    /// The legacy family writes 95 entries in its first frame and the rest in a second one
    /// (`base_apex_legacy`, `part1_write_button_mappings`).
    #[test]
    fn the_legacy_write_frame_carries_ggs_header_and_entries() {
        let entries: Vec<MappingEntry> = (0..3)
            .map(|index| MappingEntry::keyboard(index as u8, [index as u8, 0, 0, 0]))
            .collect();
        let command = MappingWriteCommand {
            protocol: MappingProtocol::Legacy,
            report_len: ONBOARD_FEATURE_REPORT_SIZE,
            layer: MappingLayer::Base,
            entries: &entries,
        };
        let mut buffer = [0xaa; ONBOARD_FEATURE_REPORT_SIZE];
        let size = command.serialize(&mut buffer, HidDeviceType::Keyboard).expect("frame");
        assert_eq!(size, 643);
        assert_eq!(&buffer[..4], &[0x00, 0x63, 0x00, 0x03]);
        assert_eq!(&buffer[4..10], &[0x00, 0x51, 0x00, 0x00, 0x00, 0x00]);
        assert_eq!(&buffer[10..16], &[0x01, 0x51, 0x01, 0x00, 0x00, 0x00]);
        assert!(buffer[22..].iter().all(|byte| *byte == 0));
    }

    /// The 2022+ family fills the feature report (`base_apex_2022_wired`, `write-button-mappings`).
    #[test]
    fn the_2022_write_frame_carries_ggs_header_and_entries() {
        let entries = [MappingEntry::keyboard(0x04, [0x04, 0, 0, 0])];
        let command = MappingWriteCommand {
            protocol: MappingProtocol::Generation2022,
            report_len: PROFILE_CHUNK_REPORT_SIZE,
            layer: MappingLayer::Meta,
            entries: &entries,
        };
        let mut buffer = [0xaa; PROFILE_CHUNK_REPORT_SIZE];
        let size = command.serialize(&mut buffer, HidDeviceType::Keyboard).expect("frame");
        assert_eq!(size, 645);
        assert_eq!(&buffer[..4], &[0x00, 0x36, 0x01, 0x01]);
        assert_eq!(&buffer[4..10], &[0x04, 0x51, 0x04, 0x00, 0x00, 0x00]);
        assert!(buffer[10..].iter().all(|byte| *byte == 0));
    }

    /// A frame never carries more entries than the family sends in one.
    #[test]
    fn a_frame_holds_at_most_the_entries_of_its_family() {
        let entries: Vec<MappingEntry> = (0..200).map(|index| MappingEntry::unbound(index as u8)).collect();
        let legacy = MappingWriteCommand {
            protocol: MappingProtocol::Legacy,
            report_len: ONBOARD_FEATURE_REPORT_SIZE,
            layer: MappingLayer::Base,
            entries: &entries,
        };
        assert_eq!(legacy.entries_per_frame(), 95);
        assert!(legacy.validate().is_err());
        let modern = MappingWriteCommand {
            protocol: MappingProtocol::Generation2022,
            report_len: PROFILE_CHUNK_REPORT_SIZE,
            layer: MappingLayer::Base,
            entries: &entries,
        };
        assert_eq!(modern.entries_per_frame(), 106);
        assert!(modern.validate().is_err());
    }

    /// The read request names the keys it wants filled in.
    #[test]
    fn the_read_request_names_the_keys() {
        let hids = [0x04u8, 0x05, 0x06];
        let command = MappingReadCommand {
            protocol: MappingProtocol::Legacy,
            report_len: ONBOARD_FEATURE_REPORT_SIZE,
            layer: MappingLayer::SecondActuation,
            hids: &hids,
        };
        let mut buffer = [0xaa; ONBOARD_FEATURE_REPORT_SIZE];
        command.serialize(&mut buffer, HidDeviceType::Keyboard).expect("frame");
        assert_eq!(&buffer[..4], &[0x00, 0xE3, 0x02, 0x03]);
        assert_eq!(&buffer[4..10], &[0x04, 0x00, 0x00, 0x00, 0x00, 0x00]);
        assert_eq!(&buffer[10..16], &[0x05, 0x00, 0x00, 0x00, 0x00, 0x00]);
    }

    /// The answer of a read holds the family header, then the entries.
    #[test]
    fn an_answer_is_read_behind_the_family_header() {
        let mut answer = vec![0x00, 0xB6, 0x00, 0x00, 0x02];
        answer.extend_from_slice(&[0x04, 0x51, 0x04, 0x00, 0x00, 0x00]);
        answer.extend_from_slice(&[0x05, 0x00, 0x00, 0x00, 0x00, 0x00]);
        let parsed = MappingReadAnswer::parse(&answer, MappingProtocol::Generation2022, 2).expect("answer");
        assert_eq!(parsed.entries.len(), 2);
        assert_eq!(parsed.entries[0].hid_code, 0x04);
        assert_eq!(parsed.entries[0].action(), MappingFunction::Keyboard);
        assert_eq!(parsed.entries[1].action(), MappingFunction::Unbound);
        assert!(MappingReadAnswer::parse(&answer[..3], MappingProtocol::Generation2022, 2).is_err());
        assert!(MappingReadAnswer::parse(&answer, MappingProtocol::Generation2022, 3).is_err());
    }

    /// GG's function vocabulary is the same in both families.
    #[test]
    fn the_function_vocabulary_is_ggs() {
        assert_eq!(MappingFunction::from_byte(0x00), MappingFunction::Unbound);
        assert_eq!(MappingFunction::from_byte(0x01), MappingFunction::MouseButton(1));
        assert_eq!(MappingFunction::from_byte(0x51), MappingFunction::Keyboard);
        assert_eq!(MappingFunction::from_byte(0x61), MappingFunction::Consumer);
        assert_eq!(MappingFunction::from_byte(0x62), MappingFunction::Meta);
        assert_eq!(MappingFunction::from_byte(0x71), MappingFunction::Macro);
        assert_eq!(MappingFunction::from_byte(0x72), MappingFunction::External);
        assert_eq!(MappingFunction::Unknown(0x99).wire_byte(), 0x99);
        for byte in 0x00..=0xFFu8 {
            assert_eq!(MappingFunction::from_byte(byte).wire_byte(), byte);
        }
    }

    // Vectors from GG's `apex_3` spec: `set_led_colors` and `global_brightness`, 33-byte output reports.
    #[test]
    fn apex_3_frames_follow_the_spec_layout() {
        let build = |command: Apex3Command| {
            let mut buffer = [0u8; APEX_3_REPORT_SIZE];
            let size = HidReportBuilder::new(HidDeviceType::Keyboard)
                .build_report(command, &mut buffer)
                .expect("apex 3 frame");
            buffer[..size].to_vec()
        };
        let mut colors = [Color::BLACK; 10];
        colors[0] = Color::new(1, 2, 3);
        colors[9] = Color::new(0xAA, 0xBB, 0xCC);
        let frame = build(Apex3Command::Colors(colors));
        assert_eq!(frame.len(), 33);
        assert_eq!(&frame[..6], &[0x00, 0x0B, 0x00, 1, 2, 3]);
        assert_eq!(&frame[30..], &[0xAA, 0xBB, 0xCC]);
        let bright = build(Apex3Command::Brightness(100));
        assert_eq!(&bright[..4], &[0x00, 0x0A, 0x00, 100]);
        assert!(bright[4..].iter().all(|&b| b == 0));
        let mut buffer = [0u8; APEX_3_REPORT_SIZE];
        assert!(
            Apex3Command::Brightness(101)
                .serialize(&mut buffer, HidDeviceType::Keyboard)
                .is_err()
        );
        assert_eq!(CommandCode::from_report_byte(0xF5), None, "a tag, never a wire byte");
    }

    fn analog_report(command: AnalogKeyCommand<'_>) -> Vec<u8> {
        let mut buffer = vec![0u8; command.report_len()];
        let size = HidReportBuilder::new(HidDeviceType::Keyboard)
            .build_report(command, &mut buffer)
            .expect("analog frame");
        buffer.truncate(size);
        buffer
    }

    // Frame shapes from GG's `apex_pro_tkl_2022` spec (via upstream).
    #[test]
    fn analog_key_frames_follow_the_spec_layout() {
        let keys = [(0x04, 47, 42), (0x1A, 21, 18)];
        let frame = analog_report(AnalogKeyCommand::HallThresholds {
            layer: HallLayer::Second,
            keys: &keys,
        });
        assert_eq!(frame.len(), PROFILE_CHUNK_REPORT_SIZE);
        assert_eq!(&frame[..11], &[0x00, 0x38, 0x61, 2, 0x02, 0x04, 47, 42, 0x1A, 21, 18]);
        assert!(frame[11..].iter().all(|&b| b == 0));

        let release = analog_report(AnalogKeyCommand::ReleaseMode(&[(0x04, 2)]));
        assert_eq!(&release[..5], &[0x00, 0x38, 0x62, 1, 0x04]);
        assert_eq!(release[5], 2);

        let tap = analog_report(AnalogKeyCommand::RapidTapEnable(true));
        assert_eq!(tap.len(), KEYBOARD_REPORT_SIZE);
        assert_eq!(&tap[..4], &[0x00, 0x38, 0x66, 1]);

        let pair = RapidTapPair {
            hid_1: 0x04,
            hid_2: 0x07,
            mode: 1,
            report_both: true,
        };
        let pairs = analog_report(AnalogKeyCommand::RapidTapPairs(&[pair]));
        assert_eq!(&pairs[..10], &[0x00, 0x38, 0x67, 1, 0, 0x04, 0x07, 0x81, 0, 0]);
    }

    #[test]
    fn analog_key_frames_refuse_what_the_spec_does_not_allow() {
        let mut buffer = vec![0u8; PROFILE_CHUNK_REPORT_SIZE];
        let builder = HidReportBuilder::new(HidDeviceType::Keyboard);
        assert!(
            builder
                .build_report(AnalogKeyCommand::ReleaseMode(&[(0x04, 1)]), &mut buffer)
                .is_err()
        );
        assert!(
            builder
                .build_report(AnalogKeyCommand::ReleaseMode(&[]), &mut buffer)
                .is_err()
        );
        assert!(
            builder
                .build_report(AnalogKeyCommand::ReleaseMode(&[(0x04, 2), (0x04, 2)]), &mut buffer)
                .is_err()
        );
        let pair = |hid_1, hid_2, mode| RapidTapPair {
            hid_1,
            hid_2,
            mode,
            report_both: false,
        };
        assert!(
            builder
                .build_report(AnalogKeyCommand::RapidTapPairs(&[pair(4, 4, 0)]), &mut buffer)
                .is_err()
        );
        assert!(
            builder
                .build_report(AnalogKeyCommand::RapidTapPairs(&[pair(4, 7, 4)]), &mut buffer)
                .is_err()
        );
        let six = [pair(4, 7, 0); 6];
        assert!(
            builder
                .build_report(AnalogKeyCommand::RapidTapPairs(&six), &mut buffer)
                .is_err()
        );
        assert!(
            builder
                .build_report(AnalogKeyCommand::RapidTapPairs(&six[..5]), &mut buffer)
                .is_ok()
        );
    }

    #[test]
    fn gen3_profile_read_follows_the_spec_header() {
        let command = Gen3ProfileReadCommand {
            fs_id: 0x82,
            size: 500,
            offset: 1000,
        };
        let mut buffer = vec![0u8; PROFILE_CHUNK_REPORT_SIZE];
        let size = HidReportBuilder::new(HidDeviceType::Keyboard)
            .build_report(command, &mut buffer)
            .unwrap();
        assert_eq!(size, PROFILE_CHUNK_REPORT_SIZE);
        assert_eq!(
            &buffer[..10],
            &[0x00, 0x83, 0x01, 0x82, 0xF4, 0x01, 0xE8, 0x03, 0x00, 0x00]
        );
        assert!(buffer[10..].iter().all(|&b| b == 0));
        for bad in [
            Gen3ProfileReadCommand { fs_id: 0x85, ..command },
            Gen3ProfileReadCommand { fs_id: 0x7F, ..command },
            Gen3ProfileReadCommand { size: 0, ..command },
            Gen3ProfileReadCommand { size: 642, ..command },
        ] {
            assert!(
                HidReportBuilder::new(HidDeviceType::Keyboard)
                    .build_report(bad, &mut buffer)
                    .is_err()
            );
        }
        assert_eq!(CommandCode::from_report_byte(0xF6), None, "a tag, never a wire byte");
    }

    #[test]
    fn display_commands_follow_the_spec_bytes() {
        let builder = HidReportBuilder::new(HidDeviceType::Keyboard);
        let mut picture = [0u8; 640];
        picture[0] = 0xAA;
        picture[639] = 0x55;
        let mut buf = vec![0u8; PROFILE_CHUNK_REPORT_SIZE];

        let size = builder
            .build_report(Apex2022DisplayCommand::ClearDirect, &mut buf)
            .unwrap();
        assert_eq!(size, KEYBOARD_REPORT_SIZE);
        assert_eq!(&buf[..3], &[0x00, 0x41, 0x00]);

        let size = builder
            .build_report(Apex2022DisplayCommand::OledReset, &mut buf)
            .unwrap();
        assert_eq!(size, KEYBOARD_REPORT_SIZE);
        assert_eq!(&buf[..4], &[0x00, 0x1F, 0x82, 0x00]);

        let size = builder
            .build_report(Apex2022DisplayCommand::Oled(&picture), &mut buf)
            .unwrap();
        assert_eq!(size, PROFILE_CHUNK_REPORT_SIZE);
        assert_eq!(&buf[..4], &[0x00, 0x1F, 0x81, 0xAA]);
        assert_eq!(buf[642], 0x55);
        assert_eq!(buf[643..], [0, 0]);

        let size = builder
            .build_report(Apex2022DisplayCommand::OnboardImage(&picture), &mut buf)
            .unwrap();
        assert_eq!(size, PROFILE_CHUNK_REPORT_SIZE);
        assert_eq!(&buf[..5], &[0x00, 0x38, 0x83, 0x00, 0xAA]);
        assert_eq!(buf[643], 0x55);
        assert!(Apex2022DisplayCommand::OnboardImage(&picture).is_persistent());
        assert!(!Apex2022DisplayCommand::Oled(&picture).is_persistent());
        assert_eq!(CommandCode::from_report_byte(0xF7), None, "a tag, never a wire byte");
    }

    #[test]
    fn device_commands_follow_the_spec_bytes() {
        let builder = HidReportBuilder::new(HidDeviceType::Keyboard);
        let mut buf = vec![0u8; PROFILE_CHUNK_REPORT_SIZE];
        let size = builder.build_report(MetaToggleCommand { hid: 0xF0 }, &mut buf).unwrap();
        assert_eq!((size, &buf[..3]), (KEYBOARD_REPORT_SIZE, &[0x00, 0x35, 0xF0][..]));
        assert!(builder.build_report(MetaToggleCommand { hid: 0 }, &mut buf).is_err());

        let size = builder
            .build_report(RegionWriteCommand { region: 4 }, &mut buf)
            .unwrap();
        assert_eq!((size, &buf[..3]), (KEYBOARD_REPORT_SIZE, &[0x00, 0x75, 0x04][..]));
        assert!(
            builder
                .build_report(RegionWriteCommand { region: 2 }, &mut buf)
                .is_err()
        );

        for (query, wire) in [(DeviceQueryCommand::Layout, 0xF2), (DeviceQueryCommand::Region, 0xF5)] {
            let size = builder.build_report(query, &mut buf).unwrap();
            assert_eq!((size, &buf[..3]), (KEYBOARD_REPORT_SIZE, &[0x00, wire, 0x00][..]));
            assert_eq!(query.parse_answer(&[0x00, wire, 0x00, 0x03]), Some((0, 3)));
            assert_eq!(query.parse_answer(&[wire, 0x01, 0x07]), Some((1, 7)));
            assert_eq!(query.parse_answer(&[0x00, 0x90, 0x00, 0x03]), None);
        }

        let command = MacroReadCommand {
            offset_events: 300,
            len_events: 150,
        };
        let size = builder.build_report(command, &mut buf).unwrap();
        assert_eq!(size, PROFILE_CHUNK_REPORT_SIZE);
        assert_eq!(&buf[..6], &[0x00, 0xB7, 0x2C, 0x01, 0x96, 0x00]);
        assert!(
            builder
                .build_report(
                    MacroReadCommand {
                        offset_events: 2300,
                        len_events: 150
                    },
                    &mut buf
                )
                .is_err()
        );
        for tag in [0xFA, 0xFB, 0xFC] {
            assert_eq!(
                CommandCode::from_report_byte(tag),
                None,
                "{tag:#04x} is a tag, never a wire byte"
            );
        }
    }
}
