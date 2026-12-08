//! [EXPERIMENTAL] Read-only full-size Apex Pro (2024) schema F decoder.
//!
//! File offsets (excluding the transport's constant ID byte) follow
//! `base_apex_pro.lisp:325-384`. No encoder or hardware commands live here.
//! Raw values are retained, without GG's actuation migration or guessed defaults.
//! Bytes alone do not establish model identity: the backup inspector separately verifies PID 0x1640.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::devices::keyboards::protocol::macho::key_tables::SLOTS_1610;
use crate::devices::keyboards::protocol::macho::profile::{
    APEX_PRO_2024_CHECKSUM_OFFSET as CRC_OFFSET, APEX_PRO_2024_PAYLOAD_LEN as PAYLOAD_LEN, KeyMapping, LightingProfile,
    OnboardProfile, RapidTap, RapidTapPair, color, compute_checksum, decode_macros, fnv1a_64, function_name, hex_of,
    schema_of, summary_of_bytes,
};
use crate::{Error, Result};

pub const SCHEMA: u16 = 0x000F;
/// The META map: one bit per HID usage, set for the keys that have a META action.
pub const META_MAP_OFFSET: usize = 42;
/// The base binding table: 128 five-byte entries, one per key slot.
pub const BASE_MAPPING_OFFSET: usize = 85;
/// The META binding table: as the base table.
pub const META_MAPPING_OFFSET: usize = 1085;
pub const ANALOG_START: usize = 48;
pub const ANALOG_COUNT: usize = 70;
pub const SECOND_MAPPING_OFFSET: usize = 725;
pub const OLED_OFFSET: usize = 1735;
pub const HALL_H_OFFSET: usize = 2375;
pub const HALL_L_OFFSET: usize = 2445;
pub const SECOND_H_OFFSET: usize = 2517;
pub const SECOND_L_OFFSET: usize = 2587;
pub const RELEASE_OFFSET: usize = 2657;
pub const TRIGGER_OFFSET: usize = 2727;
pub const PROTECTION_DURATION_OFFSET: usize = 2797;
pub const PROTECTION_SENSITIVITY_OFFSET: usize = 2801;
pub const PROTECTION_MASK_OFFSET: usize = 2871;
pub const RAPID_TAP_OFFSET: usize = 2887;
pub const MACRO_OFFSET: usize = 2938;
pub const GUID_OFFSET: usize = 12538;

/// The raw value of a second actuation point that is not set.
pub const SECOND_ACTUATION_OFF: u8 = 255;

/// Release modes. GG's `single_key_release_mode` for this keyboard (`base_apex_pro.lisp`) holds only `00` and
/// `02`; its UI reads `2 === mode` and writes `mode ? 2 : 0`. Verified against GG (`RT.pcapng`, 2026-12-08).
/// Protection Mode is not a release mode here: it is the bitmask at [`PROTECTION_MASK_OFFSET`]. The `03` and
/// `04` of older Apex Pro specs (`apex_pro_tkl_2022.lisp`) are not in this schema.
pub const RELEASE_MODE_OFF: u8 = 0;
pub const RELEASE_MODE_RAPID_TRIGGER: u8 = 2;

/// The name GG gives a release mode; a value GG never writes on this schema is named as such.
#[must_use]
pub const fn release_mode_name(mode: u8) -> &'static str {
    match mode {
        RELEASE_MODE_OFF => "Off",
        RELEASE_MODE_RAPID_TRIGGER => "Rapid Trigger",
        _ => "Unknown (not a value GG writes)",
    }
}

/// The index of a key in the analog arrays (actuation, release mode, …): `None` for a key without an
/// analog switch.
#[must_use]
pub fn analog_index(hid: u8) -> Option<usize> {
    (0..ANALOG_COUNT).find(|index| hid_at(ANALOG_START + index) == Some(hid))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct KeyPair {
    pub hid: u8,
    pub h: u8,
    pub l: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct KeyPairs {
    pub keys: Vec<KeyPair>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct KeyMode {
    pub hid: u8,
    pub mode: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct KeyModes {
    pub keys: Vec<KeyMode>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct KeySensitivity {
    pub hid: u8,
    pub sensitivity: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct KeySensitivities {
    pub keys: Vec<KeySensitivity>,
}

/// Flattened into the profile JSON so the GUI can inspect the Pro-only fields.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProSettings {
    pub read_only: bool,
    pub source: String,
    pub button_second_actuation_mappings: Vec<KeyMapping>,
    pub hall_thresholds: KeyPairs,
    pub second_actuation_thresholds: KeyPairs,
    pub release_mode: KeyModes,
    pub rapid_trigger_sensitivity: KeySensitivities,
    pub protection_mode: KeyModes,
    pub protection_mode_sensitivity: KeySensitivities,
    pub protection_mode_duration: u32,
    pub is_per_key_hall_sens: u8,
    pub global_hall_sens_percent: u8,
    pub name_null_terminator: u8,
    pub decode_notes: Vec<String>,
    /// Entire raw arrays, including unused analog entries; never discard reserved bytes.
    pub schema_f_raw: BTreeMap<String, String>,
}

fn hid_at(slot: usize) -> Option<u8> {
    SLOTS_1610.get(slot).copied().filter(|hid| *hid != 0xFF)
}

fn analog_keys() -> Vec<(u8, usize)> {
    let mut keys: Vec<_> = (0..ANALOG_COUNT)
        .filter_map(|index| hid_at(ANALOG_START + index).map(|hid| (hid, index)))
        .collect();
    keys.sort_unstable();
    keys
}

fn mappings(data: &[u8], at: usize, count: usize, first_slot: Option<usize>) -> Vec<KeyMapping> {
    (0..count)
        .map(|offset| {
            let at = at + offset * 5;
            let function = data[at];
            let codes = &data[at + 1..at + 5];
            let own = first_slot.and_then(|slot| hid_at(slot + offset));
            let binding = if function == 0 && codes == [0; 4] {
                "none"
            } else if function == 0x51 && own == Some(codes[0]) && codes[1..] == [0; 3] {
                "self"
            } else {
                "custom"
            };
            KeyMapping {
                offset,
                hid_code: own,
                function,
                function_name: function_name(function).to_string(),
                binding,
                key_codes: hex_of(codes),
                macro_index: (function == 0x71).then_some(codes[2]),
            }
        })
        .collect()
}

fn pairs(data: &[u8], high: usize, low: usize) -> KeyPairs {
    KeyPairs {
        keys: analog_keys()
            .into_iter()
            .map(|(hid, index)| KeyPair {
                hid,
                h: data[high + index],
                l: data[low + index],
            })
            .collect(),
    }
}

fn sensitivities(data: &[u8], at: usize) -> KeySensitivities {
    KeySensitivities {
        keys: analog_keys()
            .into_iter()
            .map(|(hid, index)| KeySensitivity {
                hid,
                sensitivity: data[at + index],
            })
            .collect(),
    }
}

/// Decode only complete schema F data with a valid checksum. Trailing region bytes are
/// summarized separately and do not participate in the profile CRC.
pub fn decode(data: &[u8]) -> Result<OnboardProfile> {
    if data.len() < PAYLOAD_LEN || schema_of(data) != SCHEMA {
        return Err(Error::Profile(format!(
            "Apex Pro schema F needs schema 0x000F and at least {PAYLOAD_LEN} bytes; got schema 0x{:04X}, {} bytes",
            schema_of(data),
            data.len()
        )));
    }
    let stored = u32::from_le_bytes([
        data[CRC_OFFSET],
        data[CRC_OFFSET + 1],
        data[CRC_OFFSET + 2],
        data[CRC_OFFSET + 3],
    ]);
    let computed = compute_checksum(&data[..CRC_OFFSET]);
    if stored != computed {
        return Err(Error::Profile(format!(
            "schema F CRC mismatch at 0x310C: stored {stored:08X}, computed {computed:08X}; decode refused"
        )));
    }
    let raw_name = &data[2..26];
    let name_end = raw_name.iter().position(|byte| *byte == 0).unwrap_or(raw_name.len());
    let mut notes = vec![
        "Read-only schema F; raw thresholds are not migrated to GG's newer actuation values.".to_string(),
        "Function 0 means deactivated/unassigned; it must not be treated as a self binding.".to_string(),
    ];
    let name = match std::str::from_utf8(&raw_name[..name_end]) {
        Ok(name) => name.to_string(),
        Err(_) => {
            notes.push("Profile name is not valid UTF-8; consult name_hex for exact bytes.".to_string());
            String::from_utf8_lossy(&raw_name[..name_end]).into_owned()
        }
    };
    let mut raw = BTreeMap::new();
    for (name, at, len) in [
        ("name", 2, 24),
        ("sensitivity_h", HALL_H_OFFSET, 70),
        ("sensitivity_l", HALL_L_OFFSET, 70),
        ("second_actuation_sensitivity_h", SECOND_H_OFFSET, 70),
        ("second_actuation_sensitivity_l", SECOND_L_OFFSET, 70),
        ("release_mode", RELEASE_OFFSET, 70),
        ("adaptive_trigger_sensitivity_distance", TRIGGER_OFFSET, 70),
        ("protection_mode_sensitivity", PROTECTION_SENSITIVITY_OFFSET, 70),
        ("protection_mode_enabled_bitmask", PROTECTION_MASK_OFFSET, 16),
        ("crc_padding", 12554, 2),
    ] {
        raw.insert(name.to_string(), hex_of(&data[at..at + len]));
    }
    let per_key = data[2515];
    let percentage = data[2516];
    let hall_thresholds = if per_key != 0 {
        pairs(data, HALL_H_OFFSET, HALL_L_OFFSET)
    } else {
        // GG's base_apex_pro global-percentage-lookup, (low, high), one-based nth.
        const GLOBAL: [(u8, u8); 20] = [
            (6, 6),
            (5, 6),
            (8, 10),
            (11, 13),
            (15, 18),
            (20, 23),
            (25, 28),
            (31, 35),
            (38, 42),
            (46, 50),
            (55, 59),
            (64, 70),
            (76, 82),
            (89, 96),
            (104, 113),
            (123, 133),
            (144, 156),
            (170, 184),
            (200, 208),
            (212, 217),
        ];
        let pair = percentage
            .checked_sub(1)
            .and_then(|index| GLOBAL.get(usize::from(index)));
        notes.push("Global hall-sensitivity mode: per-key raw arrays are retained in schema_f_raw.".to_string());
        match pair {
            Some(&(l, h)) => KeyPairs {
                keys: analog_keys()
                    .into_iter()
                    .map(|(hid, _)| KeyPair { hid, h, l })
                    .collect(),
            },
            None => {
                notes.push(format!(
                    "Unknown global hall level {percentage}: effective thresholds are not guessed."
                ));
                KeyPairs { keys: Vec::new() }
            }
        }
    };
    let protection_mode = KeyModes {
        keys: analog_keys()
            .into_iter()
            .map(|(hid, index)| {
                let slot = index + ANALOG_START;
                KeyMode {
                    hid,
                    mode: u8::from(data[PROTECTION_MASK_OFFSET + slot / 8] & (1 << (slot % 8)) != 0),
                }
            })
            .collect(),
    };
    let duration_at = PROTECTION_DURATION_OFFSET;
    let pro = ProSettings {
        read_only: true,
        source: "Apex Pro schema F, decoded from verified raw bytes (read-only)".to_string(),
        button_second_actuation_mappings: mappings(data, SECOND_MAPPING_OFFSET, 70, Some(ANALOG_START)),
        hall_thresholds,
        second_actuation_thresholds: pairs(data, SECOND_H_OFFSET, SECOND_L_OFFSET),
        release_mode: KeyModes {
            keys: analog_keys()
                .into_iter()
                .map(|(hid, index)| KeyMode {
                    hid,
                    mode: data[RELEASE_OFFSET + index],
                })
                .collect(),
        },
        rapid_trigger_sensitivity: sensitivities(data, TRIGGER_OFFSET),
        protection_mode,
        protection_mode_sensitivity: sensitivities(data, PROTECTION_SENSITIVITY_OFFSET),
        protection_mode_duration: u32::from_le_bytes([
            data[duration_at],
            data[duration_at + 1],
            data[duration_at + 2],
            data[duration_at + 3],
        ]),
        is_per_key_hall_sens: per_key,
        global_hall_sens_percent: percentage,
        name_null_terminator: data[26],
        decode_notes: notes,
        schema_f_raw: raw,
    };
    let lighting = LightingProfile {
        oled_illumination_options: hex_of(&data[27..33]),
        lock_key_color: color(data, 33)?,
        meta_key_color: color(data, 36)?,
        disabled_win_key_color: color(data, 39)?,
        meta_mapped_elements: hex_of(&data[META_MAP_OFFSET..META_MAP_OFFSET + 32]),
        lock_key_hid_codes: hex_of(&data[74..77]),
        win_key_hid_code: data[77],
        meta_key_background_dimmer: data[78],
        idle_mode_dimmer: data[79],
        idle_timeout_ms: u32::from_le_bytes([data[80], data[81], data[82], data[83]]),
    };
    let rapid_tap = RapidTap {
        enable: data[RAPID_TAP_OFFSET],
        pairs: (0..10)
            .map(|index| {
                let at = RAPID_TAP_OFFSET + 1 + index * 5;
                RapidTapPair {
                    hid_1: data[at],
                    hid_2: data[at + 1],
                    mode: data[at + 2] & 0x7F,
                    report_both_keys: data[at + 2] & 0x80 != 0,
                    reserved: hex_of(&data[at + 3..at + 5]),
                }
            })
            .collect(),
    };
    let (macros, macro_note) = decode_macros(data, MACRO_OFFSET, 9600);
    Ok(OnboardProfile {
        product_id: None,
        product: None,
        firmware: None,
        slot: None,
        schema: SCHEMA,
        schema_name: "f".to_string(),
        name,
        name_hex: hex_of(raw_name),
        lighting,
        meta_toggle_hid: data[84],
        button_mappings: mappings(data, BASE_MAPPING_OFFSET, 128, Some(0)),
        wheel_mappings: mappings(data, 1075, 2, None),
        button_meta_mappings: mappings(data, META_MAPPING_OFFSET, 128, Some(0)),
        wheel_meta_mappings: mappings(data, 1725, 2, None),
        oled: summary_of_bytes(data, OLED_OFFSET, 640),
        rapid_tap: Some(rapid_tap),
        macro_data: summary_of_bytes(data, MACRO_OFFSET, 9600),
        macros,
        macro_note,
        guid: hex_of(&data[GUID_OFFSET..GUID_OFFSET + 16]),
        guid_padding: hex_of(&data[12554..12556]),
        crc_stored: stored,
        crc_computed: computed,
        crc_ok: true,
        crc_region_len: CRC_OFFSET,
        payload_len: PAYLOAD_LEN,
        extra_len: data.len() - PAYLOAD_LEN,
        extra_fnv1a_64: (data.len() > PAYLOAD_LEN).then(|| fnv1a_64(&data[PAYLOAD_LEN..])),
        extra_head: (data.len() > PAYLOAD_LEN).then(|| hex_of(&data[PAYLOAD_LEN..data.len().min(PAYLOAD_LEN + 16)])),
        pro: Some(pro),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::keyboards::onboard::{OnboardProfileCodec, codec_for_bytes};
    use crate::devices::keyboards::protocol::macho::profile::{
        ApexProOnboard, OnboardWriteFrame, PROFILE_REGION_BYTES,
    };

    fn seal(data: &mut [u8]) {
        let crc = compute_checksum(&data[..CRC_OFFSET]);
        data[CRC_OFFSET..CRC_OFFSET + 4].copy_from_slice(&crc.to_le_bytes());
    }

    fn fixture() -> Vec<u8> {
        let mut data = vec![0; PAYLOAD_LEN];
        data[..2].copy_from_slice(&SCHEMA.to_le_bytes());
        data[2..6].copy_from_slice(b"Test");
        for (index, byte) in data[27..84].iter_mut().enumerate() {
            *byte = index as u8 + 1;
        }
        data[84] = 240;
        data[2515] = 1;
        // Distinct values in every analog field reveal incorrect base offsets or high/low swaps.
        for index in 0..70 {
            data[HALL_H_OFFSET + index] = 50 + index as u8;
            data[HALL_L_OFFSET + index] = 40 + index as u8;
            data[SECOND_H_OFFSET + index] = 150 + index as u8;
            data[SECOND_L_OFFSET + index] = 130 + index as u8;
            data[RELEASE_OFFSET + index] = index as u8;
            data[TRIGGER_OFFSET + index] = 2 + index as u8;
            data[PROTECTION_SENSITIVITY_OFFSET + index] = 3 + index as u8;
        }
        for slot in 0..128 {
            if let Some(hid) = hid_at(slot) {
                data[85 + slot * 5..90 + slot * 5].copy_from_slice(&[0x51, hid, 0, 0, 0]);
                data[1085 + slot * 5..1090 + slot * 5].copy_from_slice(&[0x61, 0xCD, 0, 0, 0]);
            }
        }
        let slash = SLOTS_1610.iter().position(|hid| *hid == 0x38).expect("slash slot");
        data[85 + slash * 5..90 + slash * 5].copy_from_slice(&[0x51, 0x46, 0, 0, 0]);
        data[725..730].copy_from_slice(&[0x51, 0x38, 0, 0, 0]); // analog slot 0 = HID 0x35, not A
        data[1075..1080].copy_from_slice(&[0x61, 0xB5, 0, 0, 0]);
        data[1725..1730].copy_from_slice(&[0x61, 0xB6, 0, 0, 0]);
        data[OLED_OFFSET] = 0x80;
        data[OLED_OFFSET + 639] = 0x01;
        data[PROTECTION_DURATION_OFFSET..PROTECTION_DURATION_OFFSET + 4].copy_from_slice(&0x12345678u32.to_le_bytes());
        let a_slot = SLOTS_1610.iter().position(|hid| *hid == 4).expect("A slot");
        data[PROTECTION_MASK_OFFSET + a_slot / 8] = 1 << (a_slot % 8);
        data[RAPID_TAP_OFFSET..RAPID_TAP_OFFSET + 6].copy_from_slice(&[1, 4, 7, 0x82, 0xAB, 0xCD]);
        // Deliberately opaque/invalid macro bytes must be retained, not replaced by an empty block.
        data[MACRO_OFFSET] = 0x55;
        data[GUID_OFFSET..GUID_OFFSET + 16].fill(0xA5);
        data[12554..12556].copy_from_slice(&[0x12, 0x34]);
        seal(&mut data);
        data
    }

    #[test]
    fn exact_schema_f_offsets_and_pro_hid_identity() {
        let profile = decode(&fixture()).expect("schema F");
        assert_eq!(profile.name, "Test");
        assert_eq!(profile.schema_name, "f");
        assert_eq!(profile.payload_len, 12560);
        assert_eq!(profile.crc_region_len, 0x310C);
        assert!(profile.crc_ok);
        assert_eq!(profile.meta_toggle_hid, 240);
        assert_eq!(profile.lighting.oled_illumination_options, "01 02 03 04 05 06");
        assert_eq!(
            (
                profile.lighting.lock_key_color.r,
                profile.lighting.lock_key_color.g,
                profile.lighting.lock_key_color.b
            ),
            (7, 8, 9)
        );
        assert_eq!(
            (
                profile.lighting.meta_key_color.r,
                profile.lighting.meta_key_color.g,
                profile.lighting.meta_key_color.b
            ),
            (10, 11, 12)
        );
        assert_eq!(
            (
                profile.lighting.disabled_win_key_color.r,
                profile.lighting.disabled_win_key_color.g,
                profile.lighting.disabled_win_key_color.b
            ),
            (13, 14, 15)
        );
        assert_eq!(
            profile.lighting.meta_mapped_elements,
            hex_of(&(16..48).collect::<Vec<u8>>())
        );
        assert_eq!(profile.lighting.lock_key_hid_codes, "30 31 32");
        assert_eq!(profile.lighting.win_key_hid_code, 51);
        assert_eq!(profile.lighting.meta_key_background_dimmer, 52);
        assert_eq!(profile.lighting.idle_mode_dimmer, 53);
        assert_eq!(profile.lighting.idle_timeout_ms, u32::from_le_bytes([54, 55, 56, 57]));
        assert_eq!(profile.button_mappings.len(), 128);
        assert_eq!(
            profile
                .button_mappings
                .iter()
                .filter(|entry| entry.hid_code.is_some())
                .count(),
            120
        );
        assert_eq!(profile.button_mappings[0].hid_code, Some(0x29));
        assert_eq!(profile.button_mappings[18].hid_code, Some(0x46));
        assert_eq!(profile.button_mappings[77].hid_code, Some(4));
        assert_eq!(profile.button_mappings[77].binding, "self");
        assert_eq!(profile.button_mappings[101].hid_code, Some(0x38));
        assert_eq!(profile.button_mappings[101].key_codes, "46 00 00 00");
        assert_eq!(profile.button_mappings[101].binding, "custom");
        assert_eq!(profile.button_mappings[105].hid_code, Some(0xE3));
        assert_eq!(profile.button_mappings[127].hid_code, Some(0xF8));
        for slot in [39, 41, 42, 47, 116, 117, 118, 119] {
            assert_eq!(profile.button_mappings[slot].hid_code, None);
        }
        assert_eq!(profile.wheel_mappings[0].hid_code, None);
        assert_eq!(profile.wheel_mappings[0].key_codes, "B5 00 00 00");
        assert_eq!(profile.wheel_meta_mappings[0].key_codes, "B6 00 00 00");
        assert_eq!(profile.button_meta_mappings[77].function, 0x61);
        assert_eq!(profile.oled.offset, 1735);
        assert!(
            profile
                .oled
                .bytes_hex
                .as_deref()
                .expect("OLED bytes")
                .starts_with("80 ")
        );
        assert_eq!(profile.macro_data.offset, 2938);
        assert!(
            profile
                .macro_data
                .bytes_hex
                .as_deref()
                .expect("raw macros")
                .starts_with("55 ")
        );
        assert!(profile.macro_note.is_some());
        assert_eq!(profile.guid, hex_of(&[0xA5; 16]));
        assert_eq!(profile.guid_padding, "12 34");
    }

    #[test]
    fn analog_arrays_use_full_slot_minus_48_and_bitmask_uses_full_slot() {
        let profile = decode(&fixture()).expect("schema F");
        let pro = profile.pro.expect("Pro fields");
        assert!(pro.read_only);
        assert_eq!(pro.hall_thresholds.keys.len(), 68);
        assert_eq!(pro.button_second_actuation_mappings.len(), 70);
        assert_eq!(pro.button_second_actuation_mappings[0].hid_code, Some(0x35));
        assert_eq!(pro.button_second_actuation_mappings[29].hid_code, Some(4));
        assert_eq!(pro.button_second_actuation_mappings[68].hid_code, None);
        assert_eq!(pro.button_second_actuation_mappings[69].hid_code, None);
        let a = pro.hall_thresholds.keys.iter().find(|entry| entry.hid == 4).expect("A");
        assert_eq!((a.h, a.l), (79, 69)); // full slot 77, array index 29
        let a = pro
            .second_actuation_thresholds
            .keys
            .iter()
            .find(|entry| entry.hid == 4)
            .expect("A");
        assert_eq!((a.h, a.l), (179, 159));
        assert_eq!(
            pro.release_mode
                .keys
                .iter()
                .find(|entry| entry.hid == 4)
                .expect("A")
                .mode,
            29
        );
        assert_eq!(
            pro.rapid_trigger_sensitivity
                .keys
                .iter()
                .find(|entry| entry.hid == 4)
                .expect("A")
                .sensitivity,
            31
        );
        assert_eq!(
            pro.protection_mode.keys.iter().filter(|entry| entry.mode != 0).count(),
            1
        );
        assert_eq!(
            pro.protection_mode
                .keys
                .iter()
                .find(|entry| entry.hid == 4)
                .expect("A")
                .mode,
            1
        );
        assert_eq!(pro.protection_mode_duration, 0x12345678);
        assert_eq!(pro.schema_f_raw["crc_padding"], "12 34");
        assert_eq!(pro.schema_f_raw["sensitivity_h"].split_whitespace().count(), 70);
        let tap = profile.rapid_tap.expect("Rapid Tap");
        assert_eq!(tap.enable, 1);
        assert_eq!(tap.pairs.len(), 10);
        assert_eq!((tap.pairs[0].hid_1, tap.pairs[0].hid_2, tap.pairs[0].mode), (4, 7, 2));
        assert!(tap.pairs[0].report_both_keys);
        assert_eq!(tap.pairs[0].reserved, "AB CD");
    }

    #[test]
    fn rejects_all_truncated_lengths_wrong_schema_and_corrupt_crc() {
        let mut bytes = fixture();
        for end in 0..PAYLOAD_LEN {
            assert!(decode(&bytes[..end]).is_err(), "length {end}");
        }
        bytes[0] = 0xE;
        seal(&mut bytes);
        assert!(decode(&bytes).is_err());
        bytes[0] = 0xF;
        seal(&mut bytes);
        bytes[12554] ^= 1; // CRC includes padding, not just the GUID
        assert!(decode(&bytes).is_err());
    }

    #[test]
    fn region_tail_is_not_part_of_crc_and_encoder_and_hardware_writer_remain_blocked() {
        let mut bytes = fixture();
        bytes.resize(PROFILE_REGION_BYTES, 0xA7);
        let profile = decode(&bytes).expect("full region");
        assert_eq!(profile.extra_len, 28400);
        assert_eq!(profile.extra_head, Some(hex_of(&[0xA7; 16])));
        let codec = codec_for_bytes(&bytes).expect("codec");
        assert_eq!(codec.family_name(), "Apex Pro");
        let json = codec.profile_json(&profile).expect("JSON");
        assert!(ApexProOnboard.encode_json(&json).is_err());
        assert!(ApexProOnboard.write_plan(0, &bytes).is_err());
        // Merely constructing the recovery plan is offline and never authorizes its executor.
        let plan =
            crate::devices::keyboards::protocol::macho::profile::restore_write_plan(0, &bytes).expect("offline plan");
        assert!(matches!(plan.frames.last(), Some(OnboardWriteFrame::Commit { .. })));
        const { assert!(!crate::devices::keyboards::backup::RESTORE_HARDWARE_QUALIFIED) };
    }

    #[test]
    fn global_mode_has_explicit_lookup_and_unknown_level_is_not_guessed() {
        let mut bytes = fixture();
        bytes[2515] = 0;
        bytes[2516] = 10;
        seal(&mut bytes);
        let pro = decode(&bytes).expect("global").pro.expect("Pro fields");
        assert!(
            pro.hall_thresholds
                .keys
                .iter()
                .all(|entry| (entry.l, entry.h) == (46, 50))
        );
        bytes[2516] = 0;
        seal(&mut bytes);
        let pro = decode(&bytes).expect("unknown global").pro.expect("Pro fields");
        assert!(pro.hall_thresholds.keys.is_empty());
        assert!(pro.decode_notes.iter().any(|note| note.contains("not guessed")));
    }

    #[test]
    fn unknown_functions_disabled_thresholds_and_invalid_name_bytes_are_retained() {
        let mut bytes = fixture();
        bytes[2] = 0xFF;
        bytes[85..90].copy_from_slice(&[0xFE, 0x12, 0x34, 0x56, 0x78]);
        bytes[SECOND_H_OFFSET..SECOND_H_OFFSET + 70].fill(255);
        bytes[SECOND_L_OFFSET..SECOND_L_OFFSET + 70].fill(255);
        seal(&mut bytes);
        let profile = decode(&bytes).expect("unknown bytes are not invented");
        assert_eq!(profile.button_mappings[0].function, 0xFE);
        assert_eq!(profile.button_mappings[0].function_name, "unknown");
        assert_eq!(profile.button_mappings[0].key_codes, "12 34 56 78");
        assert!(profile.name_hex.starts_with("FF "));
        let pro = profile.pro.expect("Pro fields");
        assert!(pro.decode_notes.iter().any(|note| note.contains("UTF-8")));
        assert!(
            pro.second_actuation_thresholds
                .keys
                .iter()
                .all(|entry| (entry.h, entry.l) == (255, 255))
        );
    }
}
