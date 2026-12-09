//! Keyboard models: one row per keyboard product ID that is not a plain generic keyboard. A row decides the class
//! discovery builds, the `[EXPERIMENTAL]` direct lighting frame, and how discovery finds and opens the control
//! interface. A product ID without a row is built as [`KeyboardClass::Generic`] with the default interface rules.
//! The table shape comes from upstream (Ven0m0's `models.rs`, 2026-11); the rows are the ones OpenGG already had.

use super::apex_m::m750::CONTROL_INTERFACE as APEX_M750_CONTROL_INTERFACE;
use super::apex_pro::tkl_2023::{
    APEX_9_FRAME, GEN1_FRAME, GEN3_FRAME, MINI_FRAME, MINI_WIRELESS_CABLE_FRAME, MINI_WIRELESS_RECEIVER_FRAME,
    WIRED_2023_FRAME, WIRELESS_2023_CABLE_FRAME, WIRELESS_2023_RECEIVER_FRAME, WIRELESS_2024_CABLE_FRAME,
    WIRELESS_2024_RECEIVER_FRAME,
};
use crate::devices::hid_reports::CommandCode;
use crate::devices::product_ids::*;

/// The keyboard class a product ID is built as by
/// [`DeviceManager::open_keyboard`](crate::devices::DeviceManager::open_keyboard).
///
/// The class is what answers the on-board profile protocol: [`Keyboard::onboard_codec`](super::Keyboard) is a
/// property of the class discovery built, so a keyboard only reads a profile off the board when its product ID is
/// built as the class that speaks the protocol. `Apex7` is the on-board class, and it is built for the board the
/// frames are known from and for nothing else. The `0x1614` / `0x1616` / `0x1618` platform siblings are not built as
/// `Apex7`; `0x1614` and `0x1618` are built as `ApexProTkl2023` for their `[EXPERIMENTAL]` direct lighting frame, and
/// that class passes through the codec the generic driver answers for their family (Apex Pro, Apex 7; untested:
/// nobody has read an answer from them). `0x1616` is GG's Apex 150, built as `Apex3`, and answers none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyboardClass {
    Apex3,
    Apex3Tkl,
    ApexProTkl2023,
    Apex7,
    ApexM750,
    Generic,
}

/// A direct-mode lighting frame: packet id, report length including the report-ID byte, key table, and whether the
/// `0x4B` init report precedes the first frame. `[EXPERIMENTAL]` except where `.claude/rules/experimental-protocol.md`
/// records a hardware test (the `0x3A` frame on the Apex Pro (2024) `0x1640`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DirectFrame {
    pub packet_id: CommandCode,
    pub length: usize,
    pub keys: &'static [u8],
    pub init: bool,
}

/// [EXPERIMENTAL] Which direct frame a model sends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DirectLighting {
    Fixed(DirectFrame),
    /// Picked by a `90 00` firmware poll, as OpenRGB's `SendInitialization` does: `gen3` when the board echoes
    /// `90` and reports 1.19.7 or newer, `legacy` otherwise (an un-echoed answer is Gen 1 firmware whatever its
    /// number) or when the poll fails.
    ByFirmware {
        legacy: DirectFrame,
        gen3: DirectFrame,
    },
}

impl DirectLighting {
    #[must_use]
    pub fn frame(self, gen3_firmware: bool) -> DirectFrame {
        match self {
            Self::Fixed(frame) => frame,
            Self::ByFirmware { legacy, gen3 } => {
                if gen3_firmware {
                    gen3
                } else {
                    legacy
                }
            }
        }
    }

    /// The firmware poll goes out before the first direct frame, to choose between the two frames.
    #[must_use]
    pub fn probes_firmware(self) -> bool {
        matches!(self, Self::ByFirmware { .. })
    }
}

/// One keyboard product ID.
#[derive(Debug, Clone, Copy)]
pub struct KeyboardModel {
    pub product_id: u16,
    /// The driver class discovery builds for this keyboard (see [`KeyboardClass`]).
    pub class: KeyboardClass,
    /// The direct-mode lighting frame, or `None` where the keyboard uses the older zone commands.
    pub direct: Option<DirectLighting>,
    /// Discovery opens this keyboard through raw hidraw feature reports when hidapi fails to open it: the wireless
    /// Apex Pro TKL models. `[EXPERIMENTAL]`.
    pub can_open_through_raw_hidraw: bool,
    /// The only USB interface that takes this keyboard's lighting commands; discovery ignores every other
    /// interface. Apex M750: 2 (community fork, `[EXPERIMENTAL]`).
    pub only_control_interface: Option<i32>,
    /// The interface discovery picks when the keyboard shows no vendor-defined usage page: 1 on most boards, 3 on
    /// the Apex Pro TKL 2023 Wireless (`0x1630`, `0x1632`), from the older per-model table, `[EXPERIMENTAL]`.
    pub fallback_control_interface: i32,
    /// The direct frame's key table holds only US keys and the layout query (`F2`, a 645-byte command) does not fit
    /// these 513-byte boards, so opening one warns that ISO, UK and JP keys may stay dark. The Mini boards, from
    /// GG's specs, `[EXPERIMENTAL]`.
    pub us_key_table_without_layout_query: bool,
}

const fn model(product_id: u16, class: KeyboardClass, direct: Option<DirectLighting>) -> KeyboardModel {
    KeyboardModel {
        product_id,
        class,
        direct,
        can_open_through_raw_hidraw: false,
        only_control_interface: None,
        fallback_control_interface: 1,
        us_key_table_without_layout_query: false,
    }
}

impl KeyboardModel {
    const fn raw_hidraw(mut self) -> Self {
        self.can_open_through_raw_hidraw = true;
        self
    }

    const fn only_control_interface(mut self, interface: i32) -> Self {
        self.only_control_interface = Some(interface);
        self
    }

    const fn fallback_control_interface(mut self, interface: i32) -> Self {
        self.fallback_control_interface = interface;
        self
    }

    const fn us_key_table_without_layout_query(mut self) -> Self {
        self.us_key_table_without_layout_query = true;
        self
    }
}

use KeyboardClass as C;

const GEN1: Option<DirectLighting> = Some(DirectLighting::Fixed(GEN1_FRAME));
const GEN3: Option<DirectLighting> = Some(DirectLighting::Fixed(GEN3_FRAME));
const WIRELESS_2023_RECEIVER: Option<DirectLighting> = Some(DirectLighting::Fixed(WIRELESS_2023_RECEIVER_FRAME));
const WIRELESS_2023_CABLE: Option<DirectLighting> = Some(DirectLighting::Fixed(WIRELESS_2023_CABLE_FRAME));
const WIRELESS_2024_RECEIVER: Option<DirectLighting> = Some(DirectLighting::Fixed(WIRELESS_2024_RECEIVER_FRAME));
const WIRELESS_2024_CABLE: Option<DirectLighting> = Some(DirectLighting::Fixed(WIRELESS_2024_CABLE_FRAME));
const MINI_WIRELESS_RECEIVER: Option<DirectLighting> = Some(DirectLighting::Fixed(MINI_WIRELESS_RECEIVER_FRAME));
const MINI_WIRELESS_CABLE: Option<DirectLighting> = Some(DirectLighting::Fixed(MINI_WIRELESS_CABLE_FRAME));
const WIRED_2023: Option<DirectLighting> = Some(DirectLighting::Fixed(WIRED_2023_FRAME));
const MINI: Option<DirectLighting> = Some(DirectLighting::Fixed(MINI_FRAME));
const APEX_9: Option<DirectLighting> = Some(DirectLighting::Fixed(APEX_9_FRAME));

/// Every keyboard product ID with a class or rule of its own.
pub const KEYBOARD_MODELS: &[KeyboardModel] = &[
    model(APEX_PRO, C::ApexProTkl2023, GEN1),
    model(APEX_7, C::Apex7, GEN1),
    model(APEX_PRO_TKL, C::ApexProTkl2023, GEN1),
    model(APEX_7_TKL, C::ApexProTkl2023, GEN1),
    model(APEX_5, C::ApexProTkl2023, GEN1),
    model(APEX_3, C::Apex3, None),
    model(APEX_PRO_MINI, C::ApexProTkl2023, MINI).us_key_table_without_layout_query(),
    model(APEX_9_MINI, C::ApexProTkl2023, MINI).us_key_table_without_layout_query(),
    model(APEX_3_TKL, C::Apex3Tkl, None),
    model(APEX_PRO_TKL_2023, C::ApexProTkl2023, WIRED_2023),
    model(APEX_PRO_TKL_2023_WIRELESS_2, C::ApexProTkl2023, WIRELESS_2023_RECEIVER)
        .raw_hidraw()
        .fallback_control_interface(3),
    model(APEX_PRO_TKL_2023_WIRELESS, C::ApexProTkl2023, WIRELESS_2023_CABLE)
        .raw_hidraw()
        .fallback_control_interface(3),
    model(APEX_9_TKL, C::ApexProTkl2023, APEX_9),
    model(APEX_PRO_2024, C::ApexProTkl2023, GEN1),
    model(APEX_PRO_TKL_2024, C::ApexProTkl2023, GEN3),
    model(
        APEX_PRO_TKL_WIRELESS_2024_DONGLE,
        C::ApexProTkl2023,
        WIRELESS_2024_RECEIVER,
    )
    .raw_hidraw(),
    model(APEX_PRO_TKL_WIRELESS_2024, C::ApexProTkl2023, WIRELESS_2024_CABLE).raw_hidraw(),
    model(APEX_PRO_MINI_WIRELESS_DONGLE, C::ApexProTkl2023, MINI_WIRELESS_RECEIVER)
        .raw_hidraw()
        .us_key_table_without_layout_query(),
    model(APEX_PRO_MINI_WIRELESS, C::ApexProTkl2023, MINI_WIRELESS_CABLE)
        .raw_hidraw()
        .us_key_table_without_layout_query(),
    model(APEX_PRO_MINI_2024, C::ApexProTkl2023, MINI).us_key_table_without_layout_query(),
    model(APEX_PRO_TKL_2024_CYBER, C::ApexProTkl2023, GEN3),
    model(APEX_PRO_TKL_2024_STEEL, C::ApexProTkl2023, GEN3),
    model(APEX_5_2024, C::ApexProTkl2023, GEN1),
    // GG's legacy family, as the `0x1640`: `00 3A` (spec `apex_7_2024` on `base_apex_legacy`).
    model(APEX_7_2024, C::ApexProTkl2023, GEN1),
    // GG's zone family, as the Apex 3 with the brightness byte moved (spec `apex-150`).
    model(APEX_150, C::Apex3, None),
    model(APEX_M750, C::ApexM750, None).only_control_interface(APEX_M750_CONTROL_INTERFACE),
];

#[must_use]
pub fn keyboard_model(product_id: u16) -> Option<&'static KeyboardModel> {
    KEYBOARD_MODELS.iter().find(|m| m.product_id == product_id)
}

#[must_use]
pub fn keyboard_class(product_id: u16) -> KeyboardClass {
    keyboard_model(product_id).map_or(KeyboardClass::Generic, |m| m.class)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_product_id_has_one_row() {
        let mut seen = std::collections::HashSet::new();
        for m in KEYBOARD_MODELS {
            assert!(seen.insert(m.product_id), "{:#06x} listed twice", m.product_id);
        }
    }

    #[test]
    fn only_the_direct_class_has_a_direct_frame() {
        for m in KEYBOARD_MODELS {
            if m.direct.is_some() {
                // The Apex 7 class wraps the direct class for its lighting.
                assert!(
                    matches!(m.class, KeyboardClass::ApexProTkl2023 | KeyboardClass::Apex7),
                    "{:#06x}",
                    m.product_id
                );
            }
        }
    }

    /// Every model's frame, from GG 125's specs (2026-12-09).
    #[test]
    fn each_model_sends_its_frame() {
        use CommandCode::{
            Apex2023Direct as D40, Apex2023DirectWireless as D61, ApexGen1Direct as D3A, RgbControl as D21,
        };
        /// Packet id, report length, key count, init.
        type Frame = Option<(CommandCode, usize, usize, bool)>;
        let expected: &[(u16, Frame)] = &[
            (APEX_PRO, Some((D3A, 643, 112, false))),
            (APEX_PRO_TKL, Some((D3A, 643, 112, false))),
            (APEX_5_2024, Some((D3A, 643, 112, false))),
            (APEX_7, Some((D3A, 643, 112, false))),
            (APEX_7_2024, Some((D3A, 643, 112, false))),
            (APEX_PRO_MINI, Some((D40, 513, 61, false))),
            (APEX_PRO_MINI_2024, Some((D40, 513, 61, false))),
            (APEX_PRO_TKL_2024, Some((D40, 645, 85, false))),
            (APEX_PRO_TKL_2024_CYBER, Some((D40, 645, 85, false))),
            (APEX_PRO_TKL_2024_STEEL, Some((D40, 645, 85, false))),
            (APEX_7_TKL, Some((D3A, 643, 112, false))),
            (APEX_5, Some((D3A, 643, 112, false))),
            (APEX_PRO_2024, Some((D3A, 643, 112, false))),
            (APEX_9_TKL, Some((D40, 513, 84, false))),
            (APEX_9_MINI, Some((D40, 513, 61, false))),
            (APEX_PRO_TKL_2023, Some((D40, 645, 84, false))),
            (APEX_PRO_TKL_2023_WIRELESS, Some((D21, 642, 84, false))),
            (APEX_PRO_TKL_2023_WIRELESS_2, Some((D61, 642, 84, false))),
            (APEX_PRO_TKL_WIRELESS_2024, Some((D21, 642, 85, false))),
            (APEX_PRO_TKL_WIRELESS_2024_DONGLE, Some((D61, 642, 85, false))),
            (APEX_PRO_MINI_WIRELESS, Some((D21, 642, 61, false))),
            (APEX_PRO_MINI_WIRELESS_DONGLE, Some((D61, 642, 61, false))),
            (APEX_3_TKL, None),
            (APEX_M750, None),
            (APEX_3, None),
            (APEX_150, None),
        ];
        let frame_of = |pid: u16, gen3: bool| {
            keyboard_model(pid)
                .and_then(|m| m.direct)
                .map(|d| d.frame(gen3))
                .map(|f| (f.packet_id, f.length, f.keys.len(), f.init))
        };
        for &(pid, frame) in expected {
            assert_eq!(frame_of(pid, false), frame, "{pid:#06x}");
            // No model polls the firmware any more: GG's frame does not depend on it.
            assert_eq!(frame_of(pid, true), frame, "{pid:#06x}");
        }
        assert!(
            KEYBOARD_MODELS
                .iter()
                .all(|m| !m.direct.is_some_and(DirectLighting::probes_firmware))
        );
    }

    #[test]
    fn only_the_mini_boards_warn_about_their_us_key_table() {
        for m in KEYBOARD_MODELS {
            let mini = [
                APEX_PRO_MINI,
                APEX_PRO_MINI_2024,
                APEX_9_MINI,
                APEX_PRO_MINI_WIRELESS,
                APEX_PRO_MINI_WIRELESS_DONGLE,
            ]
            .contains(&m.product_id);
            assert_eq!(m.us_key_table_without_layout_query, mini, "{:#06x}", m.product_id);
        }
    }

    #[test]
    fn classes() {
        for pid in [
            APEX_PRO,
            APEX_PRO_TKL_2023,
            APEX_PRO_TKL_2023_WIRELESS,
            APEX_PRO_TKL_2023_WIRELESS_2,
            APEX_PRO_TKL_2024,
            APEX_PRO_TKL_WIRELESS_2024_DONGLE,
            APEX_PRO_TKL_WIRELESS_2024,
            APEX_9_TKL,
            APEX_9_MINI,
            APEX_PRO_TKL,
            APEX_7_TKL,
            APEX_5,
            APEX_PRO_2024,
            APEX_PRO_MINI,
            APEX_PRO_MINI_2024,
            APEX_PRO_TKL_2024_CYBER,
            APEX_PRO_TKL_2024_STEEL,
            APEX_5_2024,
            APEX_7_2024,
            APEX_PRO_MINI_WIRELESS,
            APEX_PRO_MINI_WIRELESS_DONGLE,
        ] {
            assert_eq!(keyboard_class(pid), KeyboardClass::ApexProTkl2023, "{pid:#06x}");
        }
        assert_eq!(keyboard_class(APEX_3_TKL), KeyboardClass::Apex3Tkl);
        assert_eq!(keyboard_class(APEX_3), KeyboardClass::Apex3);
        assert_eq!(keyboard_class(APEX_7), KeyboardClass::Apex7);
        assert_eq!(keyboard_class(APEX_M750), KeyboardClass::ApexM750);
        assert_eq!(keyboard_class(APEX_150), KeyboardClass::Apex3);
        assert_eq!(keyboard_class(0xFFFF), KeyboardClass::Generic);
    }

    #[test]
    fn interface_rules_are_the_ones_discovery_had_before_the_table() {
        let raw: Vec<u16> = KEYBOARD_MODELS
            .iter()
            .filter(|m| m.can_open_through_raw_hidraw)
            .map(|m| m.product_id)
            .collect();
        assert_eq!(raw, [0x1630, 0x1632, 0x1644, 0x1646, 0x1624, 0x1626]);
        for m in KEYBOARD_MODELS {
            let pid = m.product_id;
            assert_eq!(m.only_control_interface, (pid == APEX_M750).then_some(2), "{pid:#06x}");
            let fallback = if [APEX_PRO_TKL_2023_WIRELESS, APEX_PRO_TKL_2023_WIRELESS_2].contains(&pid) {
                3
            } else {
                1
            };
            assert_eq!(m.fallback_control_interface, fallback, "{pid:#06x}");
        }
    }
}
