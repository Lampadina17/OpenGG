//! [EXPERIMENTAL] On-board profile blob of the wired Apex Pro TKL 2023 (PID 0x1628).
//!
//! Layout and checksum come from GG USBPcap captures (2026-10-14, firmware 1.19.7); see
//! docs/reconstructed/captures/apex-pro-tkl-2023.md. Nothing here has been written to a keyboard.
//! There is no known read-back command, so a caller cannot obtain the current blob yet; sending a
//! blob built from anything else would overwrite every other on-board setting.

use crate::devices::hid_reports::ProfileChunkCommand;
use crate::devices::keyboards::apex_pro::tkl_2023::{
    PROFILE_ACTUATION_OFFSET, PROFILE_RESET_OFFSET, WIRED_2023_PROFILE_SLOTS, profile_slot,
};
use crate::{Error, Result};

/// Size of the reassembled profile blob.
pub const PROFILE_LEN: usize = 12_500;
/// Offset of the little-endian CRC over `blob[..PROFILE_CHECKSUM_OFFSET]`.
pub const PROFILE_CHECKSUM_OFFSET: usize = 12_320;
/// The size of one chunk of the profile: GG writes 500 bytes a frame.
pub const PROFILE_CHUNK_SIZE: usize = 500;
/// How many chunks the profile takes.
pub const PROFILE_CHUNKS: usize = PROFILE_LEN / PROFILE_CHUNK_SIZE;

/// The offset of the table of the bindings of the base layer, schema 8.
///
/// The tables and their offsets are GG's own (`base_apex_2022_wired`, `profile_fs_device_schema_8` and
/// `keyboard_profile_device_schema_8`): the profile stores one five-byte entry per slot - the function
/// byte and the four key codes - and the HID code of a key is not stored, the slot implies it.
pub const PROFILE_MAPPINGS_OFFSET: usize = 80;
/// The offset of the table of the bindings of the META layer, schema 8.
pub const PROFILE_META_MAPPINGS_OFFSET: usize = 580;
/// The offset of the table of the bindings of the second actuation layer, schema 8.
pub const PROFILE_SECOND_MAPPINGS_OFFSET: usize = 1660;
/// The number of slots of the tables of the bindings.
pub const PROFILE_MAPPING_SLOTS: usize = 100;
/// The number of slots of the table of the second actuation layer.
pub const PROFILE_SECOND_SLOTS: usize = 70;
/// The length of one binding entry: the function byte and the four key codes.
pub const PROFILE_MAPPING_LEN: usize = 5;

/// `(actuation raw, reset raw)` for 0.1-4.0 mm, index = tenths of a mm - 1. GG's own table: the device spec's
/// `hall-thresholds-to-actuation-alist` (`apex_pro_tkl_2022`) and the identical `mm -> "l:h"` map in GG's UI bundle
/// (`app.asar`), read upstream 2026-10-25 (upstream f070eea, issue #311); it agrees with the six points read here
/// from `baseActuationMapping` on 2026-10-29. The scale is non-linear. `(47, 42)` is 1.8 mm, the board's default.
pub(crate) const ACTUATION_POINTS: [(u8, u8); 40] = [
    (5, 5),
    (5, 4),
    (6, 5),
    (8, 6),
    (10, 8),
    (12, 10),
    (14, 12),
    (16, 14),
    (18, 16),
    (21, 18),
    (24, 21),
    (27, 24),
    (30, 27),
    (33, 29),
    (36, 33),
    (39, 36),
    (43, 40),
    (47, 42),
    (52, 47),
    (57, 52),
    (62, 57),
    (68, 62),
    (74, 68),
    (81, 74),
    (88, 81),
    (95, 87),
    (104, 95),
    (114, 104),
    (124, 114),
    (134, 123),
    (147, 134),
    (161, 147),
    (175, 161),
    (189, 174),
    (197, 189),
    (206, 197),
    (215, 206),
    (224, 215),
    (224, 217),
    (224, 219),
];

/// Raw `(h, l)` hall pair (actuation, reset) of a distance in tenths of a mm (1..=40).
pub fn actuation_raw(tenths_mm: u8) -> Result<(u8, u8)> {
    usize::from(tenths_mm)
        .checked_sub(1)
        .and_then(|i| ACTUATION_POINTS.get(i).copied())
        .ok_or_else(|| {
            Error::Profile(format!(
                "Actuation {}.{} mm is outside 0.1-4.0 mm",
                tenths_mm / 10,
                tenths_mm % 10
            ))
        })
}

/// Profile checksum: the STM32 hardware CRC-32 (poly 0x04C11DB7, init 0xFFFFFFFF, no reflection,
/// no final XOR) over the data read as little-endian 32-bit words, MSB first.
///
/// Matched all 26 captured blobs (8 distinct). `data.len()` must be a multiple of 4.
pub fn profile_checksum(data: &[u8]) -> u32 {
    debug_assert!(data.len().is_multiple_of(4), "CRC input must be whole 32-bit words");
    data.chunks(4).fold(0xFFFF_FFFF, |crc, word| {
        word.iter().rev().fold(crc, |mut crc, &byte| {
            crc ^= u32::from(byte) << 24;
            for _ in 0..8 {
                crc = if crc & 0x8000_0000 != 0 {
                    (crc << 1) ^ 0x04C1_1DB7
                } else {
                    crc << 1
                };
            }
            crc
        })
    })
}

/// Whether the checksum stored at [`PROFILE_CHECKSUM_OFFSET`] matches the blob; `false` for a short blob.
pub fn checksum_matches(blob: &[u8]) -> bool {
    blob.get(PROFILE_CHECKSUM_OFFSET..PROFILE_CHECKSUM_OFFSET + 4)
        .and_then(|stored| <[u8; 4]>::try_from(stored).ok())
        .is_some_and(|stored| u32::from_le_bytes(stored) == profile_checksum(&blob[..PROFILE_CHECKSUM_OFFSET]))
}

/// Recompute and store the checksum.
pub fn seal_profile(blob: &mut [u8; PROFILE_LEN]) {
    let crc = profile_checksum(&blob[..PROFILE_CHECKSUM_OFFSET]);
    blob[PROFILE_CHECKSUM_OFFSET..PROFILE_CHECKSUM_OFFSET + 4].copy_from_slice(&crc.to_le_bytes());
}

/// Set the actuation and reset point of one analog key (by HID usage), or of every analog key when
/// `usage` is `None`, then reseal the blob. Any distance of 0.1-4.0 mm in 0.1 mm steps.
pub fn set_actuation(blob: &mut [u8; PROFILE_LEN], usage: Option<u8>, tenths_mm: u8) -> Result<()> {
    let (actuation, reset) = actuation_raw(tenths_mm)?;

    let slots: Vec<usize> = match usage {
        Some(usage) => vec![
            profile_slot(usage)
                .ok_or_else(|| Error::Profile(format!("HID usage {usage:#04x} has no analog switch")))?,
        ],
        None => (0..WIRED_2023_PROFILE_SLOTS.len()).collect(),
    };
    for slot in slots {
        blob[PROFILE_ACTUATION_OFFSET + slot] = actuation;
        blob[PROFILE_RESET_OFFSET + slot] = reset;
    }
    seal_profile(blob);
    Ok(())
}

/// Split a blob into the 25 chunk commands GG sends (500 bytes each); serialize them with `HidReportBuilder`.
///
/// The file is the profile the chunks go into: `0x80` plus the slot of the profile
/// (`config-fs-profile-1` in GG's device specification).
pub fn profile_chunks(blob: &[u8; PROFILE_LEN], file: u8) -> impl Iterator<Item = ProfileChunkCommand<'_>> {
    let file = file as u32;
    blob.chunks(ProfileChunkCommand::MAX_DATA_LEN)
        .enumerate()
        .map(move |(i, data)| ProfileChunkCommand {
            file: file as u8,
            offset: (i * ProfileChunkCommand::MAX_DATA_LEN) as u16,
            data,
        })
}

/// Write the bindings of one layer into the profile blob.
///
/// The profile stores one five-byte entry per slot - the function byte and the four key codes - and the
/// HID code of a key is not stored: the slot implies it. A slot the keyboard has no key for is left
/// empty, the way GG leaves it.
///
/// `slots` are the HID codes of the slots, in slot order; a zero is a slot no key has.
pub fn set_layer(
    blob: &mut [u8; PROFILE_LEN],
    offset: usize,
    slots: &[u8],
    entries: &[crate::devices::hid_reports::MappingEntry],
) -> Result<()> {
    if offset + slots.len() * PROFILE_MAPPING_LEN > PROFILE_LEN {
        return Err(Error::Profile(format!(
            "the table of the bindings at {offset} does not fit the profile"
        )));
    }
    for (slot, hid) in slots.iter().enumerate() {
        let at = offset + slot * PROFILE_MAPPING_LEN;
        match entries.iter().find(|entry| entry.hid_code == *hid) {
            Some(entry) => {
                blob[at] = entry.function;
                blob[at + 1..at + PROFILE_MAPPING_LEN].copy_from_slice(&entry.key_codes);
            }
            None => blob[at..at + PROFILE_MAPPING_LEN].fill(0),
        }
    }
    Ok(())
}

/// Write the bindings of every layer into the profile blob and reseal it.
///
/// `slots` are the HID codes of the firmware slots, in slot order, and `analog_slots` the first seventy of
/// them: the table of the second actuation layer is indexed by the analog slots.
pub fn set_bindings(
    blob: &mut [u8; PROFILE_LEN],
    slots: &[u8],
    analog_slots: &[u8],
    bindings: &crate::devices::keyboards::mappings::LiveBindings,
) -> Result<()> {
    set_layer(blob, PROFILE_MAPPINGS_OFFSET, slots, &bindings.base)?;
    set_layer(blob, PROFILE_META_MAPPINGS_OFFSET, slots, &bindings.meta)?;
    if let Some(entries) = &bindings.second_actuation {
        set_layer(blob, PROFILE_SECOND_MAPPINGS_OFFSET, analog_slots, entries)?;
    }
    seal_profile(blob);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checksum_matches_the_stm32_crc_unit() {
        // ST's reference value for the CRC peripheral fed the single word 0x12345678.
        assert_eq!(profile_checksum(&0x1234_5678u32.to_le_bytes()), 0xDF8A_8A2B);
    }

    #[test]
    fn set_actuation_patches_both_tables_and_reseals() {
        let mut blob = Box::new([0u8; PROFILE_LEN]);
        set_actuation(&mut blob, Some(0x1A), 20).unwrap(); // W = slot 16

        assert_eq!(blob[PROFILE_ACTUATION_OFFSET + 16], 0x39);
        assert_eq!(blob[PROFILE_RESET_OFFSET + 16], 0x34);
        assert_eq!(blob[PROFILE_ACTUATION_OFFSET + 15], 0);
        let stored = u32::from_le_bytes(
            blob[PROFILE_CHECKSUM_OFFSET..PROFILE_CHECKSUM_OFFSET + 4]
                .try_into()
                .unwrap(),
        );
        assert_eq!(stored, profile_checksum(&blob[..PROFILE_CHECKSUM_OFFSET]));
    }

    #[test]
    fn set_actuation_rejects_unknown_values_and_keys() {
        let mut blob = Box::new([0u8; PROFILE_LEN]);
        assert!(set_actuation(&mut blob, None, 0).is_err());
        assert!(set_actuation(&mut blob, None, 41).is_err());
        assert!(set_actuation(&mut blob, Some(0x29), 10).is_err()); // Esc has no slot
        assert!(blob.iter().all(|&b| b == 0), "a rejected edit must not touch the blob");

        set_actuation(&mut blob, None, 1).unwrap();
        assert!(
            blob[PROFILE_ACTUATION_OFFSET..PROFILE_ACTUATION_OFFSET + 68]
                .iter()
                .all(|&b| b == 0x05)
        );
        assert_eq!(blob[PROFILE_ACTUATION_OFFSET + 68], 0, "slots 68-69 stay unused");
    }

    /// The bindings of a layer land in the slot of their key, and the checksum is resealed.
    #[test]
    fn the_bindings_land_in_the_slot_of_their_key() {
        use crate::devices::hid_reports::{MappingEntry, MappingFunction};
        use crate::devices::keyboards::mappings::{Family, LiveBindings};
        use crate::devices::product_ids;

        let family = Family::for_product(product_ids::APEX_PRO_TKL_2023).expect("the wired 2023");
        let slots = family.slots().to_vec();
        let analog_slots = family.analog_slots();

        // The W key: the A key is bound to itself, the W key to the Control key.
        let w_slot = slots.iter().position(|hid| *hid == 0x1A).expect("the W key");
        let a_slot = slots.iter().position(|hid| *hid == 0x04).expect("the A key");
        let bindings = LiveBindings {
            base: vec![
                MappingEntry {
                    hid_code: 0x04,
                    function: MappingFunction::Keyboard.wire_byte(),
                    key_codes: [0x04, 0, 0, 0],
                },
                MappingEntry {
                    hid_code: 0x1A,
                    function: MappingFunction::Keyboard.wire_byte(),
                    key_codes: [0xE0, 0, 0, 0],
                },
            ],
            meta: Vec::new(),
            second_actuation: None,
        };

        let mut blob = Box::new([0u8; PROFILE_LEN]);
        set_bindings(&mut blob, &slots, &analog_slots, &bindings).expect("the bindings");

        // The A key keeps its own code, the W key carries the Control key.
        let at = PROFILE_MAPPINGS_OFFSET + a_slot * PROFILE_MAPPING_LEN;
        assert_eq!(blob[at], MappingFunction::Keyboard.wire_byte());
        assert_eq!(&blob[at + 1..at + 5], &[0x04, 0, 0, 0]);
        let at = PROFILE_MAPPINGS_OFFSET + w_slot * PROFILE_MAPPING_LEN;
        assert_eq!(&blob[at..at + 5], &[0x51, 0xE0, 0, 0, 0]);
        // A slot nobody bound is empty.
        let empty = slots.iter().position(|hid| *hid == 0x05).expect("the S key");
        let at = PROFILE_MAPPINGS_OFFSET + empty * PROFILE_MAPPING_LEN;
        assert_eq!(&blob[at..at + 5], &[0, 0, 0, 0, 0]);
        // The checksum follows the edit.
        let stored = u32::from_le_bytes(
            blob[PROFILE_CHECKSUM_OFFSET..PROFILE_CHECKSUM_OFFSET + 4]
                .try_into()
                .unwrap(),
        );
        assert_eq!(stored, profile_checksum(&blob[..PROFILE_CHECKSUM_OFFSET]));
    }

    #[test]
    fn chunks_follow_the_captured_header() {
        use crate::devices::hid_reports::{HidDeviceType, HidReportBuilder, PROFILE_CHUNK_REPORT_SIZE};

        let mut blob = Box::new([0u8; PROFILE_LEN]);
        blob[500] = 0xAB;
        blob[PROFILE_LEN - 1] = 0xCD;
        let builder = HidReportBuilder::new(HidDeviceType::Keyboard);
        let reports: Vec<[u8; PROFILE_CHUNK_REPORT_SIZE]> = profile_chunks(&blob, 0x80)
            .map(|chunk| {
                let mut report = [0u8; PROFILE_CHUNK_REPORT_SIZE];
                assert_eq!(
                    builder.build_report(chunk, &mut report).unwrap(),
                    PROFILE_CHUNK_REPORT_SIZE
                );
                report
            })
            .collect();

        assert_eq!(reports.len(), 25);
        // The header of the capture: the file of the profile, the size of the chunk and the offset.
        assert_eq!(
            &reports[1][..10],
            &[0x00, 0x03, 0x01, 0x80, 0xF4, 0x01, 0xF4, 0x01, 0x00, 0x00]
        );
        assert_eq!(reports[1][10], 0xAB);
        assert_eq!(&reports[24][6..8], &12_000u16.to_le_bytes());
        assert_eq!(reports[24][10 + 499], 0xCD);
        assert!(reports[24][10 + 500..].iter().all(|&b| b == 0));
    }

    /// Every chunk names the file of the profile it belongs to: `0x80` plus the slot.
    #[test]
    fn the_chunks_name_the_file_of_the_slot() {
        use crate::devices::hid_reports::{HidDeviceType, HidReportBuilder, PROFILE_CHUNK_REPORT_SIZE};

        let blob = Box::new([0u8; PROFILE_LEN]);
        let builder = HidReportBuilder::new(HidDeviceType::Keyboard);
        let report: [u8; PROFILE_CHUNK_REPORT_SIZE] = {
            let mut report = [0u8; PROFILE_CHUNK_REPORT_SIZE];
            let chunk = profile_chunks(&blob, 0x82).next().expect("the first chunk");
            builder.build_report(chunk, &mut report).expect("the report");
            report
        };
        assert_eq!(&report[1..4], &[0x03, 0x01, 0x82]);
    }

    #[test]
    fn actuation_raw_follows_ggs_table() {
        assert_eq!(actuation_raw(1).unwrap(), (5, 5));
        assert_eq!(actuation_raw(10).unwrap(), (21, 18));
        assert_eq!(actuation_raw(18).unwrap(), (47, 42));
        assert_eq!(actuation_raw(20).unwrap(), (57, 52));
        assert_eq!(actuation_raw(30).unwrap(), (134, 123));
        assert_eq!(actuation_raw(40).unwrap(), (224, 219));
        assert!(actuation_raw(0).is_err());
        assert!(actuation_raw(41).is_err());
        assert!(
            ACTUATION_POINTS.iter().all(|&(h, l)| h >= l),
            "reset never sits below actuation"
        );
    }

    #[test]
    fn checksum_matches_only_a_sealed_blob() {
        let mut blob = Box::new([0u8; PROFILE_LEN]);
        blob[7] = 0x42;
        assert!(!checksum_matches(&blob[..]));
        seal_profile(&mut blob);
        assert!(checksum_matches(&blob[..]));
        assert!(!checksum_matches(&blob[..PROFILE_CHECKSUM_OFFSET + 3]));
    }
}
