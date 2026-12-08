//! The key bindings of a keyboard: the two tables GG keeps and the conversions between them.
//!
//! GG keeps the bindings of a keyboard in two places, and the two carry the same binding in different
//! shapes:
//!
//! - **In the on-board profile**: a table of five-byte entries (`function` plus four key codes) indexed by
//!   the profile slot of the key. GG's own key table decides the slot, so the HID code of a key is implied
//!   by the slot and is not stored.
//! - **Live on the device**: a table of six-byte entries (`hid code`, `function`, four key codes) in
//!   ascending HID order. The session works with this one; it lasts until the device is reset.
//!
//! The two families of keyboards have the same two shapes but different key tables, different command
//! bytes and a different chunking, so the family of the keyboard decides all three.
//!
//! The vocabulary of the function byte is GG's own and is the same in both families; it lives in
//! [`MappingFunction`](crate::devices::hid_reports::MappingFunction).

use crate::devices::hid_reports::{MappingEntry, MappingFunction, MappingLayer, MappingProtocol};

/// One binding of a keyboard: the key, what it does and the key codes the action uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Binding {
    /// The HID usage code of the key.
    pub hid_code: u8,
    /// What the key does: see [`MappingFunction`].
    pub function: u8,
    /// The key codes the action uses: the HID usages of a keyboard binding (up to four keys), the consumer
    /// usage of a media key, the reference of a macro.
    pub key_codes: [u8; 4],
}

impl Binding {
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

/// The binding family of a keyboard: its key table and the protocol of its live frames.
#[derive(Debug, Clone, Copy)]
pub struct Family {
    /// The USB product ID of the keyboard.
    pub product_id: u16,
    /// The profile slots of the keys of the keyboard: the index is the slot, the value the HID usage
    /// code of the key, and `empty` a slot no key has.
    slots: &'static [u8],
    /// The value of a slot no key has.
    empty: u8,
    /// The HID codes the keyboard does not bind.
    ignored: &'static [u8],
    /// The HID codes the keyboard has but does not let the user bind.
    ///
    /// GG's configuration names only the programmable keys: on the Apex Pro family the F-row, the
    /// Escape key, the navigation cluster, the arrows and the numpad are not among them. A keyboard
    /// that names no such set binds every key it has.
    not_bindable: &'static [u8],
    /// The protocol of the live frames.
    protocol: MappingProtocol,
    /// The size of the feature report the live frames are written into.
    feature_report_size: usize,
}

impl Family {
    /// The family of a keyboard, by its product ID.
    ///
    /// `None` for a keyboard whose key table this crate does not carry: the bindings of such a keyboard
    /// cannot be written, because the slots its profile uses are unknown.
    pub fn for_product(product_id: u16) -> Option<Self> {
        if let Some(slots) = legacy_slots(product_id) {
            return Some(Self {
                product_id,
                slots,
                empty: 0xFF,
                ignored: &[],
                not_bindable: super::protocol::macho::key_tables::PRO_UNPROGRAMMABLE,
                protocol: MappingProtocol::Legacy,
                feature_report_size: crate::devices::hid_reports::ONBOARD_FEATURE_REPORT_SIZE,
            });
        }
        let slots = super::protocol::apex_2022::key_tables::firmware_slots(product_id)?;
        let ignored = super::protocol::apex_2022::key_tables::ignored_hids(product_id);
        let feature_report_size = super::protocol::apex_2022::key_tables::feature_report_size(product_id)?;
        Some(Self {
            product_id,
            slots,
            empty: 0x00,
            ignored,
            not_bindable: &[],
            protocol: MappingProtocol::Generation2022,
            feature_report_size,
        })
    }

    /// The HID codes of the keys the keyboard binds, in the order the live frames carry them: ascending.
    pub fn live_hids(&self) -> Vec<u8> {
        let mut hids: Vec<u8> = self
            .slots
            .iter()
            .copied()
            .filter(|hid| *hid != self.empty && !self.ignored.contains(hid))
            .collect();
        hids.sort_unstable();
        hids
    }

    /// The profile slot of a key, `None` when the keyboard does not bind it.
    pub fn slot_of(&self, hid: u8) -> Option<usize> {
        if hid == self.empty || self.ignored.contains(&hid) {
            return None;
        }
        self.slots.iter().position(|slot_hid| *slot_hid == hid)
    }

    /// Whether the user can bind this key.
    ///
    /// A key the keyboard has but GG does not bind is not programmable: the F-row, the Escape key, the
    /// navigation cluster, the arrows and the numpad of the Apex Pro family.
    pub fn is_bindable(&self, hid: u8) -> bool {
        !self.not_bindable.contains(&hid)
    }

    /// The HID code of the key in a slot, `None` when the slot holds no key.
    ///
    /// A slot can be empty: the legacy family leaves the slots of the keys it does not have at `0xFF`,
    /// the 2022+ family at `0x00`, and both name a few keys they do not bind.
    pub fn slot_key(&self, slot: usize) -> Option<u8> {
        let hid = *self.slots.get(slot)?;
        if hid == self.empty || self.ignored.contains(&hid) {
            return None;
        }
        Some(hid)
    }

    /// The HID codes of the keys that have a second actuation point, in the order the frames carry
    /// them: ascending.
    ///
    /// The first seventy firmware slots are the analog keys; two of them hold no key. GG's
    /// `device-analog-hid-codes` names the same set, and the layer of the second actuation point is
    /// carried by these keys only.
    pub fn analog_hids(&self) -> Vec<u8> {
        let mut hids: Vec<u8> = self
            .slots
            .iter()
            .take(70)
            .copied()
            .filter(|hid| *hid != self.empty && !self.ignored.contains(hid))
            .collect();
        hids.sort_unstable();
        hids
    }

    /// The HID codes of the first seventy slots, in slot order: the analog keys, the way the profile
    /// stores them.
    ///
    /// A zero is a slot no key has: the profile leaves such a slot empty.
    pub fn analog_slots(&self) -> Vec<u8> {
        self.slots
            .iter()
            .take(70)
            .map(|hid| if *hid == self.empty { 0 } else { *hid })
            .collect()
    }

    /// The protocol of the live frames.
    pub const fn protocol(&self) -> MappingProtocol {
        self.protocol
    }

    /// The size of the feature report the live frames are written into.
    pub const fn feature_report_size(&self) -> usize {
        self.feature_report_size
    }

    /// The profile slots of the keys of the keyboard.
    pub const fn slots(&self) -> &'static [u8] {
        self.slots
    }
}

/// The key table of a keyboard of the legacy Apex family, when it has one.
fn legacy_slots(product_id: u16) -> Option<&'static [u8]> {
    match product_id {
        0x1610 | 0x1612 | 0x1614 | 0x1618 | 0x1640 | 0x1650 | 0x1652 => {
            Some(super::protocol::macho::key_tables::key_slots(product_id)?)
        }
        _ => None,
    }
}

/// The slot table of a keyboard, whatever family it belongs to.
///
/// `None` when this crate carries no key table for the product: the slots of such a keyboard are
/// unknown, so its bindings can be neither read nor written.
#[must_use]
pub fn slots_of(product_id: u16) -> Option<&'static [u8]> {
    if let Some(slots) = legacy_slots(product_id) {
        return Some(slots);
    }
    super::protocol::apex_2022::key_tables::firmware_slots(product_id).copied()
}

/// The lengths the mapping tables of the known families have.
///
/// The legacy family numbers its slots like GG's `device-offset-lookup-table` (128 slots); the 2022+
/// families number theirs like the firmware's key table, one length per board. A document of the
/// editor is opened when its tables have one of these lengths.
#[must_use]
pub fn table_lengths() -> Vec<usize> {
    let mut lengths = vec![
        std::mem::size_of::<super::protocol::macho::key_tables::KeySlots>(),
        super::protocol::apex_2022::key_tables::SLOTS_161E.len(),
        super::protocol::apex_2022::key_tables::SLOTS_1628.len(),
        super::protocol::apex_2022::key_tables::SLOTS_1634.len(),
    ];
    lengths.sort_unstable();
    lengths.dedup();
    lengths
}

/// The live bindings of the layers of a keyboard.
///
/// GG writes a layer in as many frames as it takes and follows the layers with the bitmap of the keys
/// the META layer binds, so the whole set has to be written together.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LiveBindings {
    /// The bindings of the layer a key has on its own.
    pub base: Vec<MappingEntry>,
    /// The bindings of the layer a key has while the META key is held.
    pub meta: Vec<MappingEntry>,
    /// The bindings of the layer that fires past the second actuation point, when the keyboard has one.
    pub second_actuation: Option<Vec<MappingEntry>>,
}

/// The bitmap of the keys the META layer binds, one bit per HID code.
///
/// GG computes it from the META layer of the bindings (`base_apex_2022_wired`,
/// `calculate-meta-mapped-elements`): a key counts as meta-mapped when its META binding is not unbound
/// and is not an empty keyboard binding. The legacy family counts every bound key, without that second
/// exception (`base_apex_legacy`).
#[must_use]
pub fn meta_mask(entries: &[MappingEntry], strict: bool) -> [u8; 32] {
    let mut mask = [0u8; 32];
    for entry in entries {
        let bound = if strict {
            entry.function != MappingFunction::Unbound.wire_byte()
                && !(entry.function == MappingFunction::Keyboard.wire_byte() && entry.key_codes == [0; 4])
        } else {
            entry.function != MappingFunction::Unbound.wire_byte()
        };
        if !bound {
            continue;
        }
        let byte = usize::from(entry.hid_code) / 8;
        let bit = entry.hid_code & 7;
        if byte < mask.len() {
            mask[byte] |= 1 << bit;
        }
    }
    mask
}

/// Normalise a binding the way GG does before it uses one.
///
/// GG's firmware sometimes stores "this key does nothing" as a keyboard binding with no key codes at all
/// (`base_apex_2022_wired`, `fix-disabled-mappings`), and GG reads that back as an unbound key.
pub fn normalize(binding: &Binding) -> Binding {
    if binding.function == MappingFunction::Keyboard.wire_byte() && binding.key_codes == [0; 4] {
        return Binding {
            hid_code: binding.hid_code,
            function: MappingFunction::Unbound.wire_byte(),
            key_codes: [0; 4],
        };
    }
    *binding
}

/// The live entries of a layer: the bindings of the keys the keyboard binds, in the order the frame
/// carries them.
///
/// The frame carries every key of the keyboard, bound or not: GG sends the whole table, and the keys it
/// does not bind carry an unbound entry.
pub fn live_entries(family: &Family, bindings: &[Binding]) -> Vec<MappingEntry> {
    family
        .live_hids()
        .into_iter()
        .map(|hid| {
            let binding = bindings
                .iter()
                .find(|binding| binding.hid_code == hid)
                .map(normalize)
                .unwrap_or_else(|| Binding::unbound(hid));
            MappingEntry {
                hid_code: binding.hid_code,
                function: binding.function,
                key_codes: binding.key_codes,
            }
        })
        .collect()
}

/// The bitmap of the keys the META layer binds, one bit per HID code.
///
/// GG computes it from the meta layer of the bindings (`base_apex_2022_wired`,
/// `calculate-meta-mapped-elements`): a key counts as meta-mapped when its meta binding is not unbound
/// and is not an empty keyboard binding. The legacy family counts every bound key, without that second
/// exception (`base_apex_legacy`).
pub fn meta_mask_of(bindings: &[Binding]) -> [u8; 32] {
    let mut mask = [0u8; 32];
    for binding in bindings {
        if binding.function == MappingFunction::Unbound.wire_byte() {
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

/// The frames a layer is written in: the entries split the way the protocol sends them.
///
/// The legacy family sends 95 entries in its first frame and the rest in a second one; the 2022+ family
/// fills the feature report and sends as many frames as it takes.
pub fn frames(protocol: MappingProtocol, report_len: usize, entries: &[MappingEntry]) -> Vec<&[MappingEntry]> {
    let per_frame = protocol.entries_per_frame(report_len).max(1);
    entries.chunks(per_frame).collect()
}

/// The layer a binding belongs to, by the name the editor uses.
pub fn layer_by_name(name: &str) -> MappingLayer {
    match name {
        "meta" => MappingLayer::Meta,
        "dual" | "second_actuation" => MappingLayer::SecondActuation,
        _ => MappingLayer::Base,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::product_ids;

    #[test]
    fn the_apex_7_binds_the_keys_ggs_table_names() {
        let family = Family::for_product(product_ids::APEX_7).expect("the Apex 7 has a table");
        let hids = family.live_hids();
        // GG's `device-mapping-hid-codes`: the slots that hold a key, ascending.
        assert_eq!(hids.len(), 120);
        assert!(hids.windows(2).all(|pair| pair[0] < pair[1]));
        assert_eq!(hids.first(), Some(&4));
        assert_eq!(hids.last(), Some(&248));
        // The slots 120..127 carry the wheel and media codes GG writes there.
        assert!(hids.contains(&241));
        assert!(hids.contains(&248));
    }

    #[test]
    fn the_slot_of_a_key_is_ggs_own_table() {
        let family = Family::for_product(product_ids::APEX_7).expect("the Apex 7 has a table");
        // GG's `device-offset-lookup-table`: HID 4 sits in slot 11, HID 5 in slot 52.
        assert_eq!(family.slot_of(4), Some(11));
        assert_eq!(family.slot_of(5), Some(52));
        // The META cap is named by GG's own code, not by a slot of its own.
        assert_eq!(family.slot_of(0x65), None);
    }

    #[test]
    fn every_legacy_keyboard_has_its_own_table() {
        // The Apex Pro TKL has no keypad, so it binds twenty keys less than the Apex 7.
        let full = Family::for_product(product_ids::APEX_7).expect("the Apex 7 has a table");
        let tkl = Family::for_product(product_ids::APEX_PRO_TKL).expect("the TKL has a table");
        assert_eq!(full.live_hids().len(), 120);
        assert_eq!(tkl.live_hids().len(), 100);
        // A keyboard this crate knows no table of cannot have its bindings written.
        assert!(Family::for_product(0xFFFF).is_none());
    }

    #[test]
    fn the_live_table_carries_every_key_of_the_keyboard() {
        let family = Family::for_product(product_ids::APEX_7).expect("the Apex 7 has a table");
        let bindings = vec![Binding::keyboard(0x04, [0x1A, 0, 0, 0])];
        let entries = live_entries(&family, &bindings);
        assert_eq!(entries.len(), 120);
        // The frame carries the keys in ascending HID order.
        assert!(entries.windows(2).all(|pair| pair[0].hid_code < pair[1].hid_code));
        let first = entries.iter().find(|entry| entry.hid_code == 0x04).expect("A");
        assert_eq!(first.function, MappingFunction::Keyboard.wire_byte());
        assert_eq!(first.key_codes, [0x1A, 0, 0, 0]);
        // A key nobody bound is unbound.
        let other = entries.iter().find(|entry| entry.hid_code == 0x05).expect("S");
        assert_eq!(other.action(), MappingFunction::Unbound);
    }

    #[test]
    fn an_empty_keyboard_binding_reads_as_unbound() {
        let binding = Binding {
            hid_code: 4,
            function: MappingFunction::Keyboard.wire_byte(),
            key_codes: [0; 4],
        };
        assert_eq!(normalize(&binding).action(), MappingFunction::Unbound);
        // A keyboard binding with a key in it stays as it is.
        let real = Binding::keyboard(4, [0x1A, 0, 0, 0]);
        assert_eq!(normalize(&real), real);
    }

    #[test]
    fn the_meta_bitmap_marks_the_bound_keys() {
        let bindings = vec![Binding::keyboard(0x04, [0x04, 0, 0, 0]), Binding::unbound(0x05)];
        let mask = meta_mask_of(&bindings);
        assert_eq!(mask[0], 0b0001_0000);
        assert!(mask[1..].iter().all(|byte| *byte == 0));
    }

    /// The bitmap of the META layer: a key counts when its binding is not unbound and is not an empty
    /// keyboard binding. The 2022+ family applies the second exception, the legacy one does not.
    #[test]
    fn the_meta_bitmap_follows_the_rule_of_the_family() {
        let entries = vec![
            MappingEntry {
                hid_code: 0x04,
                function: MappingFunction::Keyboard.wire_byte(),
                key_codes: [0x04, 0, 0, 0],
            },
            MappingEntry {
                hid_code: 0x05,
                function: MappingFunction::Keyboard.wire_byte(),
                key_codes: [0; 4],
            },
            MappingEntry {
                hid_code: 0x06,
                function: MappingFunction::Unbound.wire_byte(),
                key_codes: [0; 4],
            },
        ];
        // The 2022+ family does not count the empty keyboard binding.
        let strict = meta_mask(&entries, true);
        assert_eq!(strict[0], 0b0001_0000);
        // The legacy family counts it.
        let loose = meta_mask(&entries, false);
        assert_eq!(loose[0], 0b0011_0000);
    }

    /// The slots the repo derived from the captures of the wired 2023 are GG's own table.
    #[test]
    fn the_slots_of_the_captures_are_ggs_own_table() {
        use crate::devices::keyboards::apex_pro::tkl_2023::WIRED_2023_PROFILE_SLOTS;
        let family = Family::for_product(product_ids::APEX_PRO_TKL_2023).expect("the wired 2023");
        // The first seventy firmware slots are the analog keys; two of them hold no key.
        let analog: Vec<u8> = family
            .slots()
            .iter()
            .take(70)
            .copied()
            .filter(|hid| *hid != 0)
            .collect();
        assert_eq!(analog, WIRED_2023_PROFILE_SLOTS.to_vec());
        // The keyboard binds ninety-one keys: the analog ones and the mechanical ones behind them.
        assert_eq!(family.live_hids().len(), 91);
        assert_eq!(family.feature_report_size(), 645);
        assert_eq!(family.protocol(), MappingProtocol::Generation2022);
    }

    #[test]
    fn the_legacy_family_sends_its_table_in_two_frames() {
        let entries: Vec<MappingEntry> = (0..120).map(|index| MappingEntry::unbound(index as u8)).collect();
        let legacy_frames = frames(MappingProtocol::Legacy, 643, &entries);
        assert_eq!(legacy_frames.len(), 2);
        assert_eq!(legacy_frames[0].len(), 95);
        assert_eq!(legacy_frames[1].len(), 25);
        // The 2022+ family fills its feature report instead.
        let modern_frames = frames(MappingProtocol::Generation2022, 645, &entries);
        assert_eq!(modern_frames.len(), 2);
        assert_eq!(modern_frames[0].len(), 106);
        assert_eq!(modern_frames[1].len(), 14);
    }

    /// The bindings of a profile the repo read out of an Apex 7, turned into the live table.
    #[test]
    fn the_bindings_of_a_real_profile_become_the_live_table() {
        let text = include_str!("../../../tests/fixtures/profile/sample-remap.json");
        let document: serde_json::Value = serde_json::from_str(text).expect("the decode report");
        let family = Family::for_product(product_ids::APEX_7).expect("the Apex 7");

        let bindings = bindings_of(&document, "button_mappings");
        let entries = live_entries(&family, &bindings);

        // The table holds every key of the keyboard, in ascending HID order.
        assert_eq!(entries.len(), 120);
        assert!(entries.windows(2).all(|pair| pair[0].hid_code < pair[1].hid_code));

        // The factory binding of a key is itself.
        let escape = entries.iter().find(|entry| entry.hid_code == 0x29).expect("Escape");
        assert_eq!(escape.action(), MappingFunction::Keyboard);
        assert_eq!(escape.key_codes, [0x29, 0, 0, 0]);

        // The macro the profile carries.
        let macro_key = entries
            .iter()
            .find(|entry| entry.action() == MappingFunction::Macro)
            .expect("the macro binding");
        assert_eq!(macro_key.hid_code, 0x48);

        // The media key of the profile, with its consumer code.
        let media = entries
            .iter()
            .find(|entry| entry.action() == MappingFunction::Consumer)
            .expect("the media binding");
        assert_eq!(media.hid_code, 0x61);
        assert_eq!(media.key_codes[0], 0xE9);

        // A key the profile leaves unbound.
        let free = entries.iter().find(|entry| entry.hid_code == 0x1A).expect("W");
        assert_eq!(free.action(), MappingFunction::Unbound);
    }

    /// The bindings of a document, read out of its table of a layer.
    ///
    /// A slot the device has no key for carries no HID code and is skipped.
    fn bindings_of(document: &serde_json::Value, table: &str) -> Vec<Binding> {
        document[table]
            .as_array()
            .expect("the table of the layer")
            .iter()
            .filter_map(|entry| {
                let hid_code = entry["hid_code"].as_u64()? as u8;
                let codes: Vec<u8> = entry["key_codes"]
                    .as_str()
                    .unwrap_or_default()
                    .split_whitespace()
                    .filter_map(|code| u8::from_str_radix(code, 16).ok())
                    .collect();
                let mut key_codes = [0u8; 4];
                for (index, code) in codes.iter().take(4).enumerate() {
                    key_codes[index] = *code;
                }
                Some(Binding {
                    hid_code,
                    function: entry["function"].as_u64().expect("the function") as u8,
                    key_codes,
                })
            })
            .collect()
    }
}
