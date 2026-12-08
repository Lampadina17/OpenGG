//! The configuration of a profile, as SteelSeries GG keeps it, and the profile blob it becomes.
//!
//! This is GG's own model: the engine holds the configuration of a profile - the JSON in its database -
//! and turns it into the blob the keyboard stores whenever a setting changes. The keyboard is never read
//! back, so the configuration *is* the truth.
//!
//! The conversion is the one of GG's own device specification (`base_apex_2022_wired`,
//! `convert-config-to-onboard`, and the device-specific part of `apex_pro_tkl_2022`): the same tables, the
//! same defaults, the same order.
//!
//! What this does not cover is the macro block: GG's engine converts the macros of its database with a
//! function of its own (`convertOnboardMacroBindings`), and the conversion is not in the specification.
//! The macro block stays empty here, and a profile with macros has to keep the one it was read with.

use serde_json::Value;

use crate::devices::hid_reports::MappingFunction;
use crate::devices::keyboards::apex_pro::tkl_2023::profile::{
    PROFILE_LEN, PROFILE_MAPPING_LEN, PROFILE_MAPPINGS_OFFSET, PROFILE_META_MAPPINGS_OFFSET,
    PROFILE_SECOND_MAPPINGS_OFFSET,
};
use crate::devices::keyboards::macros::{MacroRecord, decode_block, encode_block, record_offsets, resolve_packed};
use crate::devices::keyboards::mappings::Family;
use crate::devices::keyboards::protocol::macho::profile::MACRO_DATA_LEN;
use crate::error::{Error, Result};

/// The profile schema the configuration carries: always 3 (`base_apex_2022_wired`).
pub const PROFILE_SCHEMA: u32 = 3;
/// The device profile schema of the 2022+ family: 8 (`apex_pro_tkl_2022`, `device_schema_8_fw_range`).
pub const DEVICE_PROFILE_SCHEMA: u32 = 8;

/// The length of the name field of the profile.
pub const NAME_LEN: usize = 24;
/// The length of the GUID field of the profile.
pub const GUID_LEN: usize = 16;
/// The length of the OLED picture of the profile.
pub const OLED_LEN: usize = 640;
/// The number of slots of the table of the second actuation layer.
pub const ANALOG_SLOTS: usize = 70;
/// The number of slots of the table of the bindings.
pub const MAPPING_SLOTS: usize = 100;
/// The number of slots the configuration fills before the OLED navigation keys take the rest.
pub const MAPPED_SLOTS: usize = 94;

/// The key the META layer is reached with, as GG keeps it.
pub const META_TOGGLE_HID: u8 = 0xF0;
/// The default actuation point of a key: the raw value the key fires at (1.8 mm).
pub const DEFAULT_ACTUATION: u8 = 47;
/// The default reset point of a key: the raw value the key is released at.
pub const DEFAULT_RESET: u8 = 42;
/// The default rapid trigger sensitivity of a key.
pub const DEFAULT_RAPID_TRIGGER: u8 = 2;
/// The first key of the Rapid Tap pair of GG: the A key.
pub const RAPID_TAP_FIRST: u8 = 0x04;
/// The second key of the Rapid Tap pair of GG: the D key.
pub const RAPID_TAP_SECOND: u8 = 0x07;

/// The keys the META layer of the configuration binds, and the codes of the six OLED navigation keys GG
/// appends to the table of the bindings.
const OLED_NAVIGATION_KEYS: [u8; 6] = [205, 181, 182, 226, 233, 234];

/// One binding of the configuration: the key, what it does and the key codes the action uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConfigBinding {
    /// The HID usage code of the key.
    pub hid_code: u8,
    /// What the key does.
    pub function: u8,
    /// The key codes the action uses.
    pub key_codes: [u8; 4],
}

/// One Rapid Tap pair of the configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RapidTapPair {
    /// The first key of the pair.
    pub hid_1: u8,
    /// The second key of the pair.
    pub hid_2: u8,
    /// The mode of the pair.
    pub mode: u8,
    /// Whether the keyboard reports both keys.
    pub report_both_keys: bool,
}

/// The configuration of a profile, as GG keeps it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProfileConfig {
    /// The name of the profile, as the bytes of the name field.
    pub name: Vec<u8>,
    /// The GUID of the profile.
    pub guid: Vec<u8>,
    /// The key the META layer is reached with.
    pub meta_toggle_hid: u8,
    /// The bindings of the layer a key has on its own.
    pub base: Vec<ConfigBinding>,
    /// The bindings of the layer a key has while the META key is held.
    pub meta: Vec<ConfigBinding>,
    /// The bindings of the layer that fires past the second actuation point.
    pub second_actuation: Vec<ConfigBinding>,
    /// The actuation point and the reset point of every analog key: the HID code, the point and the reset.
    pub thresholds: Vec<(u8, u8, u8)>,
    /// The second actuation point and its reset, of every analog key.
    pub second_thresholds: Vec<(u8, u8, u8)>,
    /// The release mode of every analog key: the HID code and the mode.
    pub release_modes: Vec<(u8, u8)>,
    /// The rapid-trigger sensitivity of every analog key: the HID code and the sensitivity.
    pub rapid_trigger: Vec<(u8, u8)>,
    /// Whether the Rapid Tap is on.
    pub rapid_tap_enable: u8,
    /// The Rapid Tap pairs.
    pub rapid_tap_pairs: Vec<RapidTapPair>,
    /// The macro records of the profile, in the order the bindings resolve in.
    pub macros: Vec<MacroRecord>,
    /// The OLED picture.
    pub oled: Vec<u8>,
}

impl ProfileConfig {
    /// The configuration GG gives a new profile of a keyboard.
    ///
    /// The values are GG's own: the keys are bound to themselves, the actuation point is the default
    /// one of the firmware (1.8 mm), no key has a release mode of its own, the rapid trigger
    /// sensitivity is 2 and the Rapid Tap pair of the first two keys is on. Every profile gets its own
    /// GUID, the way GG gives every profile one.
    pub fn defaults(family: &Family) -> Self {
        let mut name = b"Default".to_vec();
        name.resize(NAME_LEN, 0);

        // Every key of the keyboard is bound to itself.
        let base = family
            .slots()
            .iter()
            .enumerate()
            .filter_map(|(slot, _)| family.slot_key(slot))
            .map(|hid| ConfigBinding {
                hid_code: hid,
                function: MappingFunction::Keyboard.wire_byte(),
                key_codes: [hid, 0, 0, 0],
            })
            .collect();

        // The analog keys get the default actuation point and the default rapid trigger sensitivity.
        let analog = family.analog_hids();
        let thresholds = analog
            .iter()
            .map(|hid| (*hid, DEFAULT_ACTUATION, DEFAULT_RESET))
            .collect();
        let second_thresholds = analog.iter().map(|hid| (*hid, 255, 255)).collect();
        let release_modes = analog.iter().map(|hid| (*hid, 0)).collect();
        let rapid_trigger = analog.iter().map(|hid| (*hid, DEFAULT_RAPID_TRIGGER)).collect();

        // The Rapid Tap pair of GG: the A key and the D key.
        let rapid_tap_pairs = if family.slot_of(RAPID_TAP_FIRST).is_some() && family.slot_of(RAPID_TAP_SECOND).is_some()
        {
            vec![RapidTapPair {
                hid_1: RAPID_TAP_FIRST,
                hid_2: RAPID_TAP_SECOND,
                mode: 0,
                report_both_keys: false,
            }]
        } else {
            Vec::new()
        };

        Self {
            name,
            guid: fresh_guid(),
            meta_toggle_hid: META_TOGGLE_HID,
            base,
            meta: Vec::new(),
            second_actuation: Vec::new(),
            thresholds,
            second_thresholds,
            release_modes,
            rapid_trigger,
            // GG's own default: the Rapid Tap is off, the pair of the A key and
            // the D key is there (`default-rapid-tap-enable-config`).
            rapid_tap_enable: 0,
            rapid_tap_pairs,
            macros: Vec::new(),
            oled: vec![0; OLED_LEN],
        }
    }

    /// Read the configuration out of the document the profile editor holds.
    ///
    /// The document is the editor's shape: the tables of the bindings are indexed by slot, the name and
    /// the GUID are hex strings, and the Rapid Tap and the OLED picture are blocks of their own. The
    /// per-key tables of the actuation, the release mode and the rapid trigger sensitivity are the ones of
    /// GG's configuration.
    ///
    /// # Errors
    ///
    /// Returns an error when a table the profile needs is missing.
    pub fn from_document(document: &Value) -> Result<Self> {
        let name = hex_of(document.get("name_hex"), NAME_LEN);
        let guid = hex_of(document.get("guid_hex"), GUID_LEN);
        let meta_toggle_hid = document.get("meta_toggle_hid").and_then(Value::as_u64).unwrap_or(0) as u8;
        let base = bindings_of_document(document, "button_mappings")?;
        let meta = bindings_of_document(document, "button_meta_mappings")?;
        let second_actuation = bindings_of_document(document, "button_second_actuation_mappings").unwrap_or_default();
        let thresholds = pairs_of(document, "hall_thresholds", "h", "l");
        let second_thresholds = pairs_of(document, "second_actuation_thresholds", "h", "l");
        let release_modes = values_of(document, "release_mode", "mode");
        let rapid_trigger = values_of(document, "rapid_trigger_sensitivity", "sensitivity");
        let rapid_tap = document.get("rapid_tap");
        let rapid_tap_enable = rapid_tap
            .and_then(|value| value.get("enable"))
            .and_then(Value::as_u64)
            .unwrap_or(0) as u8;
        let rapid_tap_pairs = rapid_tap
            .and_then(|value| value.get("pairs"))
            .and_then(Value::as_array)
            .map(|pairs| {
                pairs
                    .iter()
                    .map(|pair| RapidTapPair {
                        hid_1: pair.get("hid_1").and_then(Value::as_u64).unwrap_or(0) as u8,
                        hid_2: pair.get("hid_2").and_then(Value::as_u64).unwrap_or(0) as u8,
                        mode: pair.get("mode").and_then(Value::as_u64).unwrap_or(0) as u8,
                        report_both_keys: pair.get("report_both_keys").and_then(Value::as_u64).unwrap_or(0) != 0,
                    })
                    .collect()
            })
            .unwrap_or_default();
        let oled = hex_of(document.get("oled").and_then(|value| value.get("bytes_hex")), OLED_LEN);
        let macros = Self::macros_of_document(document)?;
        let mut config = Self {
            name,
            guid,
            meta_toggle_hid,
            base,
            meta,
            second_actuation,
            thresholds,
            second_thresholds,
            release_modes,
            rapid_trigger,
            rapid_tap_enable,
            rapid_tap_pairs,
            macros,
            oled,
        };
        config.point_the_macro_bindings();
        Ok(config)
    }

    /// The macro records of the document, decoded out of its macro block.
    ///
    /// A document without a macro block has no macros: the block is empty, not missing.
    fn macros_of_document(document: &Value) -> Result<Vec<MacroRecord>> {
        let Some(text) = document
            .get("macro_data")
            .and_then(|field| field.get("bytes_hex"))
            .and_then(Value::as_str)
        else {
            return Ok(Vec::new());
        };
        let bytes = hex_of(Some(&Value::String(text.to_string())), MACRO_DATA_LEN);
        let (records, note) = decode_block(&bytes);
        if let Some(reason) = note {
            return Err(Error::InvalidConfig(format!(
                "the macro block did not parse ({reason}), so it cannot be written"
            )));
        }
        Ok(records.into_iter().map(|entry| entry.record).collect())
    }

    /// Point the bindings that name a macro at the record they name.
    ///
    /// A binding carries the offset of its record in the block, in four-byte units: the block is
    /// written packed, so the offsets are recomputed here and the bindings follow the records.
    fn point_the_macro_bindings(&mut self) {
        let offsets = record_offsets(&self.macros);
        for layer in [&mut self.base, &mut self.meta, &mut self.second_actuation] {
            for binding in layer.iter_mut() {
                if binding.function != MappingFunction::Macro.wire_byte() {
                    continue;
                }
                let index = binding.key_codes[2];
                let Some(ordinal) = resolve_packed(&self.macros, index) else {
                    continue;
                };
                let Some(offset) = offsets.get(ordinal) else {
                    continue;
                };
                let Ok(offset) = u8::try_from(*offset) else {
                    continue;
                };
                binding.key_codes[2] = offset;
            }
        }
    }

    /// Read the configuration out of the JSON GG keeps in its database.
    ///
    /// # Errors
    ///
    /// Returns an error when a field GG always writes is missing or has the wrong shape.
    pub fn from_json(settings: &Value) -> Result<Self> {
        let name = bytes_of(settings, &["name", "characters"], NAME_LEN);
        let guid = bytes_of(settings, &["guid", "bytes"], GUID_LEN);
        let meta_toggle_hid = settings
            .get("meta_toggle_hid")
            .and_then(|value| value.get("code"))
            .and_then(Value::as_u64)
            .unwrap_or(0) as u8;
        let base = bindings_of(settings, "button_mappings")?;
        let meta = bindings_of(settings, "button_meta_mappings")?;
        let second_actuation = bindings_of(settings, "button_second_actuation_mappings").unwrap_or_default();
        let thresholds = pairs_of(settings, "hall_thresholds", "h", "l");
        let second_thresholds = pairs_of(settings, "second_actuation_thresholds", "h", "l");
        let release_modes = values_of(settings, "release_mode", "mode");
        let rapid_trigger = values_of(settings, "rapid_trigger_sensitivity", "sensitivity");
        let rapid_tap_enable = settings
            .get("rapid_tap_enable")
            .and_then(|value| value.get("enabled"))
            .and_then(Value::as_u64)
            .unwrap_or(0) as u8;
        let rapid_tap_pairs = settings
            .get("rapid_tap_pairs")
            .and_then(|value| value.get("pairs"))
            .and_then(Value::as_array)
            .map(|pairs| {
                pairs
                    .iter()
                    .map(|pair| RapidTapPair {
                        hid_1: pair.get("hid_1").and_then(Value::as_u64).unwrap_or(0) as u8,
                        hid_2: pair.get("hid_2").and_then(Value::as_u64).unwrap_or(0) as u8,
                        mode: pair.get("mode").and_then(Value::as_u64).unwrap_or(0) as u8,
                        report_both_keys: pair.get("report_both_keys").and_then(Value::as_u64).unwrap_or(0) != 0,
                    })
                    .collect()
            })
            .unwrap_or_default();
        let oled = bytes_of(settings, &["oled_display", "data"], OLED_LEN);
        Ok(Self {
            name,
            guid,
            meta_toggle_hid,
            base,
            meta,
            second_actuation,
            thresholds,
            second_thresholds,
            release_modes,
            rapid_trigger,
            rapid_tap_enable,
            rapid_tap_pairs,
            macros: Vec::new(),
            oled,
        })
    }
}

/// A byte field of the document, read out of a hex string and padded to the length of the field.
fn hex_of(value: Option<&Value>, len: usize) -> Vec<u8> {
    let mut bytes = value
        .and_then(Value::as_str)
        .map(|text| {
            text.split_whitespace()
                .filter_map(|part| u8::from_str_radix(part, 16).ok())
                .collect::<Vec<u8>>()
        })
        .unwrap_or_default();
    bytes.truncate(len);
    bytes.resize(len, 0);
    bytes
}

/// The bindings of one layer of the document: the entries are indexed by slot and found by their HID code.
fn bindings_of_document(document: &Value, layer: &str) -> Result<Vec<ConfigBinding>> {
    let table = document
        .get(layer)
        .and_then(Value::as_array)
        .ok_or_else(|| Error::InvalidConfig(format!("the profile holds no {layer} table")))?;
    Ok(table
        .iter()
        .filter_map(|entry| {
            let hid_code = entry.get("hid_code").and_then(Value::as_u64)? as u8;
            let function = entry.get("function").and_then(Value::as_u64).unwrap_or(0) as u8;
            Some(ConfigBinding {
                hid_code,
                function,
                key_codes: key_codes_of(entry),
            })
        })
        .collect())
}

/// The four code bytes of a binding.
///
/// The document carries them as a hex string ("04 00 00 00") and the database of GG as an array
/// (`[4, 0, 0, 0]`); both shapes are read.
fn key_codes_of(entry: &Value) -> [u8; 4] {
    let mut codes = [0u8; 4];
    if let Some(text) = entry.get("key_codes").and_then(Value::as_str) {
        for (index, code) in text
            .split_whitespace()
            .filter_map(|part| u8::from_str_radix(part, 16).ok())
            .take(4)
            .enumerate()
        {
            codes[index] = code;
        }
        return codes;
    }
    if let Some(list) = entry.get("key_codes").and_then(Value::as_array) {
        for (index, code) in list.iter().take(4).enumerate() {
            codes[index] = code.as_u64().unwrap_or(0) as u8;
        }
    }
    codes
}

/// A GUID for a new profile, the way GG gives every profile its own.
///
/// The bytes come from the clock and the process: a GUID only has to be different from the one of the
/// other profiles, and this one is not the GUID of anything.
fn fresh_guid() -> Vec<u8> {
    use std::hash::{Hash, Hasher};

    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|since| since.as_nanos())
        .unwrap_or_default()
        .hash(&mut hasher);
    std::process::id().hash(&mut hasher);

    let mut guid = Vec::with_capacity(GUID_LEN);
    let mut state = hasher.finish();
    for _ in 0..GUID_LEN {
        guid.push((state & 0xFF) as u8);
        state = state.rotate_left(8) ^ (state >> 29);
    }
    guid
}

/// A byte field of the configuration, padded with zeros to the length of the field.
fn bytes_of(settings: &Value, path: &[&str], len: usize) -> Vec<u8> {
    let mut bytes = settings
        .get(path[0])
        .and_then(|value| value.get(path[1]))
        .and_then(Value::as_array)
        .map(|values| {
            values
                .iter()
                .filter_map(Value::as_u64)
                .map(|value| value as u8)
                .collect::<Vec<u8>>()
        })
        .unwrap_or_default();
    bytes.truncate(len);
    bytes.resize(len, 0);
    bytes
}

/// The bindings of one layer of the configuration.
fn bindings_of(settings: &Value, layer: &str) -> Result<Vec<ConfigBinding>> {
    let buttons = settings
        .get("mappings")
        .and_then(|value| value.get(layer))
        .and_then(|value| value.get("buttons"))
        .and_then(Value::as_array)
        .ok_or_else(|| Error::InvalidConfig(format!("the configuration holds no {layer} table")))?;
    Ok(buttons
        .iter()
        .filter_map(|button| {
            let hid_code = button.get("hid_code").and_then(Value::as_u64)? as u8;
            let function = button.get("function").and_then(Value::as_u64).unwrap_or(0) as u8;
            let mut key_codes = [0u8; 4];
            if let Some(codes) = button.get("key_codes").and_then(Value::as_array) {
                for (index, code) in codes.iter().take(4).enumerate() {
                    key_codes[index] = code.as_u64().unwrap_or(0) as u8;
                }
            }
            Some(ConfigBinding {
                hid_code,
                function,
                key_codes,
            })
        })
        .collect())
}

/// A per-key table of the configuration: the HID code and one value of every key.
fn values_of(settings: &Value, field: &str, name: &str) -> Vec<(u8, u8)> {
    settings
        .get(field)
        .and_then(|value| value.get("keys"))
        .and_then(Value::as_array)
        .map(|keys| {
            keys.iter()
                .filter_map(|key| {
                    let hid = key.get("hid").and_then(Value::as_u64)? as u8;
                    Some((hid, key.get(name).and_then(Value::as_u64).unwrap_or(0) as u8))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// A per-key table of the configuration: the HID code and two values of every key.
fn pairs_of(settings: &Value, field: &str, first: &str, second: &str) -> Vec<(u8, u8, u8)> {
    settings
        .get(field)
        .and_then(|value| value.get("keys"))
        .and_then(Value::as_array)
        .map(|keys| {
            keys.iter()
                .filter_map(|key| {
                    let hid = key.get("hid").and_then(Value::as_u64)? as u8;
                    Some((
                        hid,
                        key.get(first).and_then(Value::as_u64).unwrap_or(0) as u8,
                        key.get(second).and_then(Value::as_u64).unwrap_or(0) as u8,
                    ))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Build the profile blob of the 2022+ family out of the configuration, the way GG does.
///
/// The layout is the one of GG's own device specification (`base_apex_2022_wired`,
/// `profile_fs_device_schema_8` and `device_profile_schema_8`), and the values are the ones GG writes:
/// the lighting block with its fixed defaults, the tables of the bindings, the actuation points, the
/// Rapid Tap block and the GUID. The checksum is computed the way the keyboard computes it.
///
/// # Errors
///
/// Returns an error when the configuration does not hold the fields the blob needs.
pub fn build_profile(config: &ProfileConfig, family: &Family) -> Result<[u8; PROFILE_LEN]> {
    let mut blob = [0u8; PROFILE_LEN];
    let slots = family.slots();
    if slots.len() < MAPPING_SLOTS {
        return Err(Error::InvalidConfig(format!(
            "the key table of the keyboard holds {} slots, the profile wants {MAPPING_SLOTS}",
            slots.len()
        )));
    }

    // The schema word and the name.
    blob[0..4].copy_from_slice(&PROFILE_SCHEMA.to_le_bytes());
    blob[4..4 + NAME_LEN].copy_from_slice(&config.name);

    // The lighting block, with the values GG writes (`convert-config-to-onboard`).
    const LIGHTING: usize = 28;
    blob[LIGHTING] = 255; // the brightness of the lock keys
    blob[LIGHTING + 1..LIGHTING + 4].copy_from_slice(&[255, 255, 255]); // their colour
    blob[LIGHTING + 4..LIGHTING + 8].copy_from_slice(&[83, 57, 71, 227]); // their HID codes
    blob[LIGHTING + 8] = 255; // the brightness of the META keys
    blob[LIGHTING + 9..LIGHTING + 12].copy_from_slice(&[255, 32, 0]); // their colour
    // The bitmap of the keys the META layer binds.
    blob[LIGHTING + 12..LIGHTING + 44].copy_from_slice(&meta_mask(config, family));
    blob[LIGHTING + 44] = 10; // the dimmer behind the META keys
    // The three reserved bytes stay zero.

    // The keyboard block.
    const KEYBOARD: usize = 76;
    blob[KEYBOARD..KEYBOARD + 4].copy_from_slice(&u32::from(config.meta_toggle_hid).to_le_bytes());

    // The tables of the bindings.
    let mut base = mapping_table(&config.base, slots);
    // GG appends the six OLED navigation keys to the table of the bindings
    // (`convert-config-to-onboard-device-specific`).
    for (index, code) in OLED_NAVIGATION_KEYS.iter().enumerate() {
        let at = (MAPPED_SLOTS + index) * PROFILE_MAPPING_LEN;
        base[at] = MappingFunction::Consumer.wire_byte();
        base[at + 1] = *code;
    }
    let meta = mapping_table(&config.meta, slots);
    blob[PROFILE_MAPPINGS_OFFSET..PROFILE_MAPPINGS_OFFSET + MAPPING_SLOTS * PROFILE_MAPPING_LEN].copy_from_slice(&base);
    blob[PROFILE_META_MAPPINGS_OFFSET..PROFILE_META_MAPPINGS_OFFSET + MAPPING_SLOTS * PROFILE_MAPPING_LEN]
        .copy_from_slice(&meta);

    // The device profile.
    const DEVICE_PROFILE: usize = 1080;
    blob[DEVICE_PROFILE..DEVICE_PROFILE + 4].copy_from_slice(&DEVICE_PROFILE_SCHEMA.to_le_bytes());
    // The actuation points of the analog keys, by slot.
    let mut sensitivity_h = vec![0u8; ANALOG_SLOTS];
    let mut sensitivity_l = vec![0u8; ANALOG_SLOTS];
    for (hid, point, reset) in &config.thresholds {
        if let Some(slot) = slot_of(family, *hid) {
            if slot < ANALOG_SLOTS {
                sensitivity_h[slot] = *point;
                sensitivity_l[slot] = *reset;
            }
        }
    }
    blob[1084..1084 + ANALOG_SLOTS].copy_from_slice(&sensitivity_h);
    blob[1154..1154 + ANALOG_SLOTS].copy_from_slice(&sensitivity_l);
    // The zone levels and the key subscriptions: the defaults of the device.
    blob[1224..1224 + 12].copy_from_slice(&[4, 0, 0, 0, 4, 0, 0, 0, 4, 0, 0, 0]);

    // The multi actuation block: the second actuation points, the release modes, the rapid trigger
    // sensitivity, the protection and the table of the second layer.
    const MULTI: usize = 1306;
    let mut second_h = vec![0u8; ANALOG_SLOTS];
    let mut second_l = vec![0u8; ANALOG_SLOTS];
    for (hid, point, reset) in &config.second_thresholds {
        if let Some(slot) = slot_of(family, *hid) {
            if slot < ANALOG_SLOTS {
                second_h[slot] = *point;
                second_l[slot] = *reset;
            }
        }
    }
    blob[MULTI..MULTI + ANALOG_SLOTS].copy_from_slice(&second_h);
    blob[MULTI + 70..MULTI + 140].copy_from_slice(&second_l);
    let mut release_modes = vec![0u8; ANALOG_SLOTS];
    for (hid, mode) in &config.release_modes {
        if let Some(slot) = slot_of(family, *hid) {
            if slot < ANALOG_SLOTS {
                release_modes[slot] = *mode;
            }
        }
    }
    blob[MULTI + 140..MULTI + 210].copy_from_slice(&release_modes);
    let mut sensitivity = vec![0u8; ANALOG_SLOTS];
    for (hid, value) in &config.rapid_trigger {
        if let Some(slot) = slot_of(family, *hid) {
            if slot < ANALOG_SLOTS {
                sensitivity[slot] = *value;
            }
        }
    }
    blob[MULTI + 210..MULTI + 280].copy_from_slice(&sensitivity);
    // The protection: the defaults of the firmware.
    blob[MULTI + 280..MULTI + 284].copy_from_slice(&500u32.to_le_bytes());
    blob[MULTI + 284..MULTI + 354].copy_from_slice(&[20u8; ANALOG_SLOTS]);
    // The table of the second layer.
    let second = mapping_table(&config.second_actuation, slots);
    blob[PROFILE_SECOND_MAPPINGS_OFFSET..PROFILE_SECOND_MAPPINGS_OFFSET + ANALOG_SLOTS * PROFILE_MAPPING_LEN]
        .copy_from_slice(&second[..ANALOG_SLOTS * PROFILE_MAPPING_LEN]);

    // The OLED picture: the field always holds 640 bytes.
    let mut oled = config.oled.clone();
    oled.resize(OLED_LEN, 0);
    blob[2010..2010 + OLED_LEN].copy_from_slice(&oled);

    // The Rapid Tap block: the ten pairs first, then the switch
    // ase_apex_2022_wired, struct rapid_tap).
    const RAPID_TAP: usize = 2650;
    for (index, pair) in config.rapid_tap_pairs.iter().take(10).enumerate() {
        let at = RAPID_TAP + index * 5;
        blob[at] = pair.hid_1;
        blob[at + 1] = pair.hid_2;
        blob[at + 2] = pair.mode | if pair.report_both_keys { 0x80 } else { 0 };
    }
    blob[RAPID_TAP + 50] = config.rapid_tap_enable;

    // The macro block: the records of the macros, packed from its start, the rest zero padding
    // (`macro_events`, the engine's `macro-data-size`).
    const MACROS: usize = 2704;
    let macros = encode_block(&config.macros, MACRO_DATA_LEN)?;
    blob[MACROS..MACROS + MACRO_DATA_LEN].copy_from_slice(&macros);

    // The GUID: the field always holds 16 bytes.
    let mut guid = config.guid.clone();
    guid.resize(GUID_LEN, 0);
    blob[12304..12304 + GUID_LEN].copy_from_slice(&guid);

    // The checksum, the way the keyboard computes it.
    crate::devices::keyboards::apex_pro::tkl_2023::profile::seal_profile(&mut blob);
    Ok(blob)
}

/// The table of the bindings, one entry per slot.
fn mapping_table(bindings: &[ConfigBinding], slots: &[u8]) -> Vec<u8> {
    let mut table = vec![0u8; MAPPING_SLOTS * PROFILE_MAPPING_LEN];
    for binding in bindings {
        let Some(slot) = slots.iter().position(|hid| *hid == binding.hid_code) else {
            continue;
        };
        if slot >= MAPPING_SLOTS {
            continue;
        }
        let at = slot * PROFILE_MAPPING_LEN;
        table[at] = binding.function;
        table[at + 1..at + PROFILE_MAPPING_LEN].copy_from_slice(&binding.key_codes);
    }
    table
}

/// The slot of a key in the profile of the keyboard.
fn slot_of(family: &Family, hid: u8) -> Option<usize> {
    family.slots().iter().position(|slot_hid| *slot_hid == hid)
}

/// The bitmap of the keys the META layer binds, one bit per HID code.
///
/// GG computes it from the META layer of the bindings (`base_apex_2022_wired`,
/// `calculate-meta-mapped-elements`): a key counts when its META binding is not unbound and is not an
/// empty keyboard binding.
fn meta_mask(config: &ProfileConfig, _family: &Family) -> [u8; 32] {
    let mut mask = [0u8; 32];
    for binding in &config.meta {
        let bound = binding.function != MappingFunction::Unbound.wire_byte()
            && !(binding.function == MappingFunction::Keyboard.wire_byte() && binding.key_codes == [0; 4]);
        if !bound {
            continue;
        }
        let byte = usize::from(binding.hid_code) / 8;
        let bit = binding.hid_code & 7;
        if byte < mask.len() {
            mask[byte] |= 1 << bit;
        }
    }
    mask
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::keyboards::protocol::apex_2022::key_tables;
    use crate::devices::product_ids;
    use serde_json::json;

    fn family() -> Family {
        Family::for_product(product_ids::APEX_PRO_TKL_2023).expect("the wired 2023")
    }

    #[test]
    fn the_configuration_is_read_out_of_the_json_gg_keeps() {
        let settings = json!({
            "name": {"characters": [67, 111, 110, 102, 105, 103]},
            "guid": {"bytes": [1, 2, 3]},
            "meta_toggle_hid": {"code": 240},
            "mappings": {
                "button_mappings": {"buttons": [
                    {"function": 81, "hid_code": 4, "key_codes": [4, 0, 0, 0]}
                ]},
                "button_meta_mappings": {"buttons": [
                    {"function": 97, "hid_code": 4, "key_codes": [205, 0, 0, 0]}
                ]},
                "button_second_actuation_mappings": {"buttons": []}
            },
            "hall_thresholds": {"keys": [{"h": 46, "hid": 4, "l": 42}]},
            "second_actuation_thresholds": {"keys": [{"h": 255, "hid": 4, "l": 255}]},
            "release_mode": {"keys": [{"hid": 4, "mode": 2}]},
            "rapid_trigger_sensitivity": {"keys": [{"hid": 4, "sensitivity": 2}]},
            "rapid_tap_enable": {"enabled": 1},
            "rapid_tap_pairs": {"pairs": [
                {"hid_1": 4, "hid_2": 7, "mode": 0, "report_both_keys": 0}
            ]},
            "oled_display": {"data": [1, 2, 3]}
        });
        let config = ProfileConfig::from_json(&settings).expect("the configuration");
        assert_eq!(
            config.name,
            vec![
                67, 111, 110, 102, 105, 103, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0
            ]
        );
        assert_eq!(config.guid[0], 1);
        assert_eq!(config.meta_toggle_hid, 240);
        assert_eq!(config.base.len(), 1);
        assert_eq!(config.base[0].key_codes, [4, 0, 0, 0]);
        assert_eq!(config.thresholds, vec![(4, 46, 42)]);
        assert_eq!(config.release_modes, vec![(4, 2)]);
        assert_eq!(config.rapid_tap_pairs[0].hid_2, 7);
        assert_eq!(config.oled.len(), OLED_LEN);
        assert_eq!(&config.oled[..3], &[1, 2, 3]);
    }

    #[test]
    fn the_macros_of_a_document_go_into_the_blob() {
        // A document with one macro and a key bound to it.
        let block = crate::devices::keyboards::macros::encode_default_block(&[MacroRecord::once(vec![
            crate::devices::keyboards::macros::MacroEvent::Key { key: 4, down: true },
            crate::devices::keyboards::macros::MacroEvent::Wait { ms: 30 },
            crate::devices::keyboards::macros::MacroEvent::Key { key: 4, down: false },
        ])])
        .expect("the block");
        let document = json!({
            "name_hex": "41 42 43 44",
            "guid_hex": "00 01 02 03 04 05 06 07 08 09 0A 0B 0C 0D 0E 0F",
            "meta_toggle_hid": 240,
            "button_mappings": [
                {"offset": 0, "hid_code": 4, "function": 113, "key_codes": "00 00 00 00"},
            ],
            "button_meta_mappings": [],
            "macro_data": {"bytes_hex": crate::devices::keyboards::protocol::macho::profile::hex_of(&block)},
        });
        let config = ProfileConfig::from_document(&document).expect("the configuration");
        assert_eq!(config.macros.len(), 1, "the macro of the document is read");
        // The binding names the record at the offset 0.
        assert_eq!(config.base[0].key_codes[2], 0);
        let blob = build_profile(&config, &family()).expect("the blob");
        // The binding of the key names the record: the third code byte of the slot.
        let a_slot = key_tables::SLOTS_1628
            .iter()
            .position(|hid| *hid == 0x04)
            .expect("the A key");
        let at = PROFILE_MAPPINGS_OFFSET + a_slot * PROFILE_MAPPING_LEN;
        assert_eq!(blob[at], 0x71, "the function of a macro binding");
        assert_eq!(blob[at + 3], 0, "the offset of the record the binding names");
        // The block of the macros is at 2704: the header, then the three events.
        assert_eq!(&blob[2704..2712], &[0x77, 0x01, 0x03, 0x00, 0x01, 0x01, 0x0F, 0x00]);
        assert_eq!(&blob[2712..2716], &[0x02, 0x04, 0x01, 0x01]);
        assert_eq!(&blob[2716..2720], &[0x04, 0x00, 0x1E, 0x00]);
        assert_eq!(&blob[2720..2724], &[0x02, 0x04, 0x01, 0x00]);
    }

    #[test]
    fn the_key_codes_of_a_document_are_read_out_of_its_hex_string() {
        // The document carries the codes as a hex string; the database of GG as an array.
        let document = json!({
            "button_mappings": [
                {"offset": 0, "hid_code": 4, "function": 81, "key_codes": "1A 04 00 00"},
            ],
            "button_meta_mappings": [],
        });
        let bindings = bindings_of_document(&document, "button_mappings").expect("the bindings");
        assert_eq!(bindings[0].key_codes, [0x1A, 0x04, 0x00, 0x00]);
    }

    #[test]
    fn the_blob_carries_the_values_gg_writes() {
        let config = ProfileConfig {
            name: vec![65; NAME_LEN],
            guid: vec![7; GUID_LEN],
            meta_toggle_hid: 0xF0,
            base: vec![ConfigBinding {
                hid_code: 0x04,
                function: 0x51,
                key_codes: [0x04, 0, 0, 0],
            }],
            meta: vec![ConfigBinding {
                hid_code: 0x05,
                function: 0x61,
                key_codes: [0xE9, 0, 0, 0],
            }],
            thresholds: vec![(0x1A, 46, 42)],
            release_modes: vec![(0x1A, 2)],
            rapid_trigger: vec![(0x1A, 2)],
            rapid_tap_enable: 1,
            rapid_tap_pairs: vec![RapidTapPair {
                hid_1: 4,
                hid_2: 7,
                mode: 0,
                report_both_keys: false,
            }],
            ..ProfileConfig::default()
        };
        let blob = build_profile(&config, &family()).expect("the blob");

        // The schema word and the name.
        assert_eq!(&blob[0..4], &3u32.to_le_bytes());
        assert_eq!(blob[4], 65);
        // The lighting block: the defaults of GG.
        assert_eq!(blob[28], 255);
        assert_eq!(&blob[29..32], &[255, 255, 255]);
        assert_eq!(&blob[32..36], &[83, 57, 71, 227]);
        assert_eq!(blob[36], 255);
        assert_eq!(&blob[37..40], &[255, 32, 0]);
        assert_eq!(blob[40] & 0x01, 0, "the bitmap of the META layer");
        assert_eq!(blob[72], 10);
        // The key of the META layer.
        assert_eq!(&blob[76..80], &0xF0u32.to_le_bytes());
        // The table of the bindings: the A key is bound to itself, and the six OLED keys follow.
        let a_slot = key_tables::SLOTS_1628
            .iter()
            .position(|hid| *hid == 0x04)
            .expect("the A key");
        let at = PROFILE_MAPPINGS_OFFSET + a_slot * PROFILE_MAPPING_LEN;
        assert_eq!(&blob[at..at + 5], &[0x51, 0x04, 0, 0, 0]);
        let oled = PROFILE_MAPPINGS_OFFSET + MAPPED_SLOTS * PROFILE_MAPPING_LEN;
        assert_eq!(&blob[oled..oled + 5], &[0x61, 205, 0, 0, 0]);
        assert_eq!(&blob[oled + 5..oled + 10], &[0x61, 181, 0, 0, 0]);
        // The device profile.
        assert_eq!(&blob[1080..1084], &8u32.to_le_bytes());
        let w_slot = key_tables::SLOTS_1628
            .iter()
            .position(|hid| *hid == 0x1A)
            .expect("the W key");
        assert_eq!(blob[1084 + w_slot], 46, "the actuation point of the W key");
        assert_eq!(blob[1154 + w_slot], 42, "the reset point of the W key");
        // The zone levels of the device.
        assert_eq!(&blob[1224..1236], &[4, 0, 0, 0, 4, 0, 0, 0, 4, 0, 0, 0]);
        // The release mode and the rapid trigger sensitivity.
        assert_eq!(blob[1446 + w_slot], 2);
        assert_eq!(blob[1516 + w_slot], 2);
        // The protection: the defaults of the firmware.
        assert_eq!(&blob[1586..1590], &500u32.to_le_bytes());
        assert!(blob[1590..1660].iter().all(|byte| *byte == 20));
        // The Rapid Tap block.
        assert_eq!(&blob[2650..2655], &[4, 7, 0, 0, 0]);
        assert_eq!(blob[2700], 1, "the Rapid Tap switch");
        // The GUID and the checksum.
        assert_eq!(blob[12304], 7);
        let stored = u32::from_le_bytes(blob[12320..12324].try_into().unwrap());
        assert_eq!(
            stored,
            crate::devices::keyboards::apex_pro::tkl_2023::profile::profile_checksum(&blob[..12320])
        );
    }
}
