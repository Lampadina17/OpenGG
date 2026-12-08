//! [EXPERIMENTAL] Hardware canary for on-board key remapping on the Apex Pro 2024 (`0x1640`, firmware
//! 4.16.8).
//!
//! This is the narrow path that qualifies the profile writer, one step at a time, after an earlier write of a
//! *reconstructed* schema `0x000F` profile left the keyboard sending random input. Why that happened, and why
//! this path is built the way it is, comes from the firmware itself (`keyboard-app.bin` 4.16.8, load base
//! `0x0800A000`):
//!
//! - the profile loader (`0x080198F8`) reads the header of file `0x200 | n`, accepts schema `0x000F`, runs the
//!   STM32 CRC over `0xC43` words and compares it with the word at `0x310C`;
//! - on a CRC mismatch it calls `0x080171A8`, which only clears the slot's "valid" bit **in RAM** (no flash
//!   write) so the selector falls back to a default configuration;
//! - on a CRC match the content is loaded **as it is**, with no further check.
//!
//! So the CRC guards against torn or corrupt writes, never against wrong content: a recomputed CRC over a
//! wrong table is exactly what caused the random input. The only protection against that is content that is
//! exact to the byte. Every plan here therefore:
//!
//! 1. starts from a complete 40-window region read **twice** from the keyboard, identical both times, with the
//!    observed identity, schema `0x000F` and a valid CRC; no byte is ever synthesized;
//! 2. changes nothing (`Identity`) or one normal keyboard entry of the base table plus the CRC (`Remap`);
//! 3. is checked by a diff that admits only those offsets before a single frame is built;
//! 4. travels in the frames of [`restore_write_plan`], the ones matched byte for byte against GG's capture;
//! 5. never targets the slot that is running, and never deploys by itself.
//!
//! A write is only qualified by its read-back: [`verify_readback`] compares the complete region read after
//! the commit with the image that was sent. Deploying a slot needs a [`DeployProof`], which only a fresh read
//! that matches the journal of a verified canary can produce.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::devices::hid_reports::MappingFunction;
use crate::devices::keyboards::Keyboard;
use crate::devices::keyboards::backup::sha256_hex;
use crate::devices::keyboards::protocol::macho::profile::{
    APEX_PRO_2024_CHECKSUM_OFFSET, OnboardWritePlan, PROFILE_REGION_BYTES, ProfileImage, compute_checksum,
    restore_write_plan, schema_of,
};
use crate::devices::product_ids::APEX_PRO_2024;
use crate::error::{Error, Result};

/// The only firmware this path was qualified against.
pub const CANARY_FIRMWARE: &str = "4.16.8";
// The layout of the schema `0x000F` profile has one home: the schema (GG's `base_apex_pro.lisp`). GG's own
// RShift capture lands on `85 + 103 * 5 = 0x258`.
pub use crate::devices::keyboards::apex_pro::gen3::schema_f::{
    ANALOG_COUNT, BASE_MAPPING_OFFSET, HALL_H_OFFSET, HALL_L_OFFSET, META_MAP_OFFSET, META_MAPPING_OFFSET,
    RELEASE_MODE_OFF, RELEASE_MODE_RAPID_TRIGGER, RELEASE_OFFSET, SECOND_ACTUATION_OFF, SECOND_H_OFFSET,
    SECOND_L_OFFSET, SECOND_MAPPING_OFFSET,
};
/// One binding entry: the function byte and four key codes.
pub const ENTRY_LEN: usize = 5;
/// Format tag of a canary journal record.
pub const JOURNAL_FORMAT: &str = "opengg-canary-2024/1";
/// File name of the record inside a journal directory.
pub const RECORD_NAME: &str = "record.json";

/// One base-layer key binding: the key `from` (HID usage) sends the normal key `to` (HID usage).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyRemap {
    pub from: u8,
    pub to: u8,
}

/// What a canary changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CanaryChange {
    /// Rewrite the bytes that were read, unchanged: qualifies the transport without changing content.
    Identity,
    /// Bind the key `from` (HID usage) to the normal key `to` (HID usage) in the base layer. Refused when
    /// the key already sends `to`.
    Remap { from: u8, to: u8 },
    /// Set several base-layer bindings at once. A key that already sends its target is left alone; the set
    /// is refused when it changes nothing.
    Remaps { keys: Vec<KeyRemap> },
    /// Base-layer bindings and META-layer actions together, as the Keybind page writes them. Keys that already
    /// do what is asked are left alone; the set is refused when it changes nothing.
    Keys {
        base: Vec<KeyRemap>,
        meta: Vec<MetaRemap>,
        #[serde(default)]
        actuation: Vec<ActuationSet>,
        #[serde(default)]
        dual: Vec<DualSet>,
        #[serde(default)]
        release: Vec<ReleaseSet>,
    },
}

impl CanaryChange {
    fn pairs(&self) -> Vec<KeyRemap> {
        match self {
            Self::Identity => Vec::new(),
            Self::Remap { from, to } => vec![KeyRemap { from: *from, to: *to }],
            Self::Remaps { keys } => keys.clone(),
            Self::Keys { base, .. } => base.clone(),
        }
    }

    fn metas(&self) -> Vec<MetaRemap> {
        match self {
            Self::Keys { meta, .. } => meta.clone(),
            _ => Vec::new(),
        }
    }

    fn actuations(&self) -> Vec<ActuationSet> {
        match self {
            Self::Keys { actuation, .. } => actuation.clone(),
            _ => Vec::new(),
        }
    }

    fn duals(&self) -> Vec<DualSet> {
        match self {
            Self::Keys { dual, .. } => dual.clone(),
            _ => Vec::new(),
        }
    }

    fn releases(&self) -> Vec<ReleaseSet> {
        match self {
            Self::Keys { release, .. } => release.clone(),
            _ => Vec::new(),
        }
    }
}

/// Rapid Trigger on or off for one analog key: its byte of the release-mode array at [`RELEASE_OFFSET`].
///
/// Verified against GG (`RT.pcapng`, 2026-12-08, GG 80.0.0, fw 4.16.8, board ANSI): Rapid Trigger off and then on
/// for every key wrote only that array, `02 -> 00` and back `00 -> 02`, for 61 keys, LWin included, and the CRC.
/// The seven keys the ANSI board does not have (`0x32`, `0x64`, `0x87`..`0x8B`) kept `02` both times: GG's "every
/// key" is [`BoardLayout::in_all_second`]. Tested from OpenGG on the Apex Pro Gen 3 `0x1640` (fw 4.16.8, Windows),
/// 2026-12-08. GG writes only `00` and `02` (`single_key_release_mode` in
/// `base_apex_pro.lisp`); the same capture shows the live frame `32 47 {hid mode}×71` before each write.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseSet {
    pub hid: u8,
    pub rapid_trigger: bool,
}

/// One release mode a plan changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReleaseChange {
    pub hid: u8,
    pub index: usize,
    pub before: u8,
    pub after: u8,
}

/// The dual binding of one analog key: what it sends at its second actuation point, and where that point is.
///
/// Verified against GG (2026-12-07, fw 4.16.8, RShift, analog index 55):
/// - `C.pcapng`: Mute with a second point of 4.0 mm wrote the dual entry at 725 + 5 × index
///   (`00 e2 00 00 00 -> 61 e2 00 00 00`) and the second point at 2517 / 2587 + index (`ff/ff -> d7/c9`).
/// - `1.pcapng` (from the config GG read in `0.pcapng`): Dual actuation at 4.0 mm on every key wrote the second point
///   of 61 keys, LWin included, with no dual binding at all; Mute on A then wrote only A's entry (`61 e2`). The second
///   point stands on its own: a key may have one without a dual binding.
/// - `D.pcapng`: removing the dual binding wrote only the function byte back to `00`; the code and the second point
///   stay, as for META.
/// - `E.pcapng`: moving the second point to 2.0 mm wrote only its two bytes (`d7/c9 -> 37/32`); the live frames on
///   the way (2.7, 2.3, 2.1, 1.9 mm) are all [`GG_ACTUATION_STEPS`], the table of the first point.
///
/// - `2.pcapng`: every key's second point to 2.0 mm (the same 61 keys); `3.pcapng`: A's dual binding from Mute to B
///   wrote `61 e2 -> 51 05`, the shape of a META key binding.
///
/// - `4.pcapng` / `6.pcapng`: removing B or Mute wrote only the function byte to `00`; `5.pcapng`: Mute again wrote
///   `00 05 -> 61 e2`; `6.pcapng`: Dual actuation off wrote `ff/ff` to the second point of the same 61 keys.
///
/// A dual binding on LWin has no capture yet and is refused; LWin's second point is written, as GG does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DualSet {
    pub hid: u8,
    /// The new action, or `None` to keep the one there.
    #[serde(default)]
    pub action: Option<MetaAction>,
    /// The new second point as (fire, reset): one of [`GG_ACTUATION_STEPS`], or `(255, 255)` for none; `None` keeps
    /// it.
    #[serde(default)]
    pub point: Option<(u8, u8)>,
}

/// One dual binding a plan changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DualChange {
    pub hid: u8,
    pub index: usize,
    pub before: [u8; ENTRY_LEN],
    pub after: [u8; ENTRY_LEN],
    /// The second point (fire, reset) before and after; `(255, 255)` is none.
    pub point_before: (u8, u8),
    pub point_after: (u8, u8),
}

/// Whether the planner may rewrite a dual entry: empty, a single normal key or a media key, the shapes the captures
/// show (the same as a META entry).
#[must_use]
pub fn dual_entry_editable(entry: &[u8]) -> bool {
    meta_entry_editable(entry)
}

/// The analog index of a key whose second actuation point the planner may write. Unlike the first point, GG stores
/// LWin's (`1.pcapng`).
///
/// # Errors
///
/// A key with no analog switch.
pub fn second_point_index(hid: u8) -> Result<usize> {
    crate::devices::keyboards::apex_pro::gen3::schema_f::analog_index(hid)
        .ok_or_else(|| Error::Profile(format!("key 0x{hid:02X} has no analog switch")))
}

/// The offset of a key's dual binding entry.
///
/// # Errors
///
/// As [`actuation_index`].
pub fn dual_entry_offset(hid: u8) -> Result<usize> {
    Ok(SECOND_MAPPING_OFFSET + ENTRY_LEN * actuation_index(hid)?)
}

/// The actuation point of one key: the raw values it fires at and resets at, one of GG's steps.
///
/// Verified against GG (2026-12-07, fw 4.16.8): `A.pcapng` set A to 3.0 mm and back to 1.8 mm, and GG wrote
/// only A's byte of the fire array at 2375 (`2e -> 80`) and of the reset array at 2445 (`2a -> 76`), plus the
/// CRC. `attuazione.pcapng` (every key: 0.1, 0.2, 0.3, 0.4, 1.8 mm) wrote the same two arrays and nothing else.
/// `ognistep.pcapng` (LWin, every step 0.1..4.0 mm) gave the 40 steps of [`GG_ACTUATION_STEPS`], and showed that
/// GG never stores LWin's point in the config (only sends it live), so LWin is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActuationSet {
    pub hid: u8,
    /// The raw value the key fires at (array at [`HALL_H_OFFSET`]).
    pub actuation: u8,
    /// The raw value the key resets at (array at [`HALL_L_OFFSET`]).
    pub reset: u8,
}

/// LWin: GG sends its point live but never stores it in the config.
const ACTUATION_REFUSED: [u8; 1] = [0xE3];

/// The layout the keyboard reports to the `f4` query ([`crate::devices::hid_reports::OnboardLayoutQueryCommand`]):
/// what GG last stored with `74`, from its Keyboard Layout setting. Not a hardware fact: a US board can hold
/// ISO when GG was set to UK English, as on the reference board until 2026-12-07.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct BoardLayout {
    /// GG's layout id: 0 ANSI, 1 ISO, 3 JIS (`base_apex_legacy.lisp`).
    pub layout_id: u8,
    /// GG's region id: 1 US, 3 UK, 4 DE, 6 FR, 8 Nordic, 13 JP (`apex_pro_2024/configuration.js`).
    pub region_id: u8,
}

impl BoardLayout {
    /// Decode the answer to `f4`: `<layout id> <region id>` then zeros. Anything else (another report still in
    /// the queue, a layout id GG does not know) is not an answer.
    #[must_use]
    pub fn from_reply(reply: &[u8]) -> Option<Self> {
        match reply {
            [layout_id @ 0..=4, region_id, rest @ ..] if rest.iter().all(|b| *b == 0) => Some(Self {
                layout_id: *layout_id,
                region_id: *region_id,
            }),
            _ => None,
        }
    }

    /// The name of the layout, as GG's settings show it.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self.layout_id {
            0 => "ANSI",
            1 => "ISO",
            3 => "JIS",
            _ => "unknown",
        }
    }

    /// The analog keys this layout does not have: what "every key" leaves alone, as GG does.
    ///
    /// ISO is GG's own set (`attuazione.pcapng`, board set to ISO): it skipped `0x31` and the five JIS keys and
    /// changed the other 61, `0x32` and `0x64` included. ANSI is the keys OpenGG draws: the two ISO keys and the
    /// JIS ones are not on the board. JIS has no capture: it is answered as ANSI, the board OpenGG draws.
    #[must_use]
    pub const fn absent_keys(self) -> &'static [u8] {
        match self.layout_id {
            1 => &[0x31, 0x87, 0x88, 0x89, 0x8A, 0x8B],
            _ => &[0x32, 0x64, 0x87, 0x88, 0x89, 0x8A, 0x8B],
        }
    }

    /// Whether "every key" includes `hid` on this layout: a key whose point OpenGG writes, that the layout has.
    #[must_use]
    pub fn in_all(self, hid: u8) -> bool {
        actuation_index(hid).is_ok() && !self.absent_keys().contains(&hid)
    }

    /// Whether "every key" includes `hid` for the second actuation point: the keys of [`Self::in_all`] and LWin,
    /// whose second point GG stores (`1.pcapng`, ANSI: 61 keys).
    #[must_use]
    pub fn in_all_second(self, hid: u8) -> bool {
        self.in_all(hid) || hid == 0xE3 && second_point_index(hid).is_ok()
    }
}

/// The layout OpenGG draws, for a keyboard that did not answer `f4`.
pub const ANSI: BoardLayout = BoardLayout {
    layout_id: 0,
    region_id: 1,
};

/// The (actuation, reset) pairs GG sends for 0.1, 0.2, … 4.0 mm, as captured (`ognistep.pcapng`,
/// `attuazione.pcapng`, `A.pcapng`). The planner writes no other pair.
pub const GG_ACTUATION_STEPS: [(u8, u8); 40] = [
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
    (23, 20),
    (26, 23),
    (28, 25),
    (31, 28),
    (34, 31),
    (38, 34),
    (42, 38),
    (46, 42),
    (50, 46),
    (55, 50),
    (60, 55),
    (65, 60),
    (71, 65),
    (77, 71),
    (84, 77),
    (91, 84),
    (99, 91),
    (108, 99),
    (118, 108),
    (128, 118),
    (134, 128),
    (151, 139),
    (165, 152),
    (180, 165),
    (188, 184),
    (197, 192),
    (206, 201),
    (215, 197),
    (215, 199),
    (215, 201),
];

/// The analog index of a key whose actuation point the planner may write.
///
/// # Errors
///
/// A key with no analog switch, or LWin.
pub fn actuation_index(hid: u8) -> Result<usize> {
    if ACTUATION_REFUSED.contains(&hid) {
        return Err(Error::Profile(format!(
            "key 0x{hid:02X}: GG never stores its actuation point in the config, so it is left alone"
        )));
    }
    crate::devices::keyboards::apex_pro::gen3::schema_f::analog_index(hid)
        .ok_or_else(|| Error::Profile(format!("key 0x{hid:02X} has no analog switch")))
}

/// One actuation point a plan changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActuationChange {
    pub hid: u8,
    pub index: usize,
    /// (actuation, reset) before and after.
    pub before: (u8, u8),
    pub after: (u8, u8),
}

/// What a key does while META is held.
///
/// Verified against GG (`metabindingset.pcapng` / `metabindingreset.pcapng`, 2026-12-07, fw 4.16.8): META +
/// RShift → Play/Pause wrote the META entry `00 00 00 00 00 -> 61 cd 00 00 00` and set bit 0xE5 of the META map
/// at offset 42; removing it wrote only the function byte back to `00` (the code stays, `00 cd 00 00 00`) and
/// cleared the bit. Nothing else changed but the CRC.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "code", rename_all = "snake_case")]
pub enum MetaAction {
    /// No META action: the key does what it does without META.
    Clear,
    /// A normal key (HID usage).
    Key(u8),
    /// A media key (consumer usage, one of [`MEDIA_CODES`]).
    Media(u8),
}

/// One META-layer action to set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MetaRemap {
    pub from: u8,
    pub action: MetaAction,
}

/// The function byte of a media key entry.
pub const MEDIA_FUNCTION: u8 = 0x61;
/// The consumer usages GG's media keys send: next, previous, play/pause, mute, volume up, volume down.
pub const MEDIA_CODES: [u8; 6] = [0xB5, 0xB6, 0xCD, 0xE2, 0xE9, 0xEA];

/// Whether the canary may rewrite a META entry: empty, or a single normal or media key. GG's own META
/// actions (function 0x62: brightness, profile, macro recording, …) are left alone.
#[must_use]
pub fn meta_entry_editable(entry: &[u8]) -> bool {
    let keyboard = MappingFunction::Keyboard.wire_byte();
    match entry[0] {
        0x00 => true,
        f if f == keyboard => is_normal_key(entry[1]) && entry[2..5] == [0, 0, 0],
        MEDIA_FUNCTION => MEDIA_CODES.contains(&entry[1]) && entry[2..5] == [0, 0, 0],
        _ => false,
    }
}

/// The offset of a key's META entry.
///
/// # Errors
///
/// As [`entry_offset`].
pub fn meta_entry_offset(hid: u8) -> Result<usize> {
    Ok(entry_offset(hid)? - BASE_MAPPING_OFFSET + META_MAPPING_OFFSET)
}

/// One binding entry a plan changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntryChange {
    pub hid: u8,
    /// Whether the entry is of the META layer (otherwise the base layer).
    pub meta: bool,
    pub offset: usize,
    pub before: [u8; ENTRY_LEN],
    pub after: [u8; ENTRY_LEN],
}

/// What one key of the base layer holds in a region.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct KeyBinding {
    pub hid: u8,
    /// The function byte (`0x51` is a normal key).
    pub function: u8,
    /// The four key codes.
    pub codes: [u8; 4],
    /// Whether the canary may rebind it: a single normal key binding on a normal key.
    pub editable: bool,
}

/// The base-layer bindings of every key the Apex Pro 2024 has, read from a checked region.
///
/// # Errors
///
/// A region that is not schema `0x000F` with a valid CRC.
pub fn base_bindings(region: &[u8]) -> Result<Vec<KeyBinding>> {
    check_region(region)?;
    let keyboard = MappingFunction::Keyboard.wire_byte();
    let mut keys = Vec::new();
    for hid in 0..=u8::MAX {
        let Ok(offset) = entry_offset(hid) else {
            continue;
        };
        let entry = &region[offset..offset + ENTRY_LEN];
        let codes = [entry[1], entry[2], entry[3], entry[4]];
        keys.push(KeyBinding {
            hid,
            function: entry[0],
            codes,
            editable: is_normal_key(hid) && entry[0] == keyboard && is_normal_key(codes[0]) && codes[1..] == [0, 0, 0],
        });
    }
    Ok(keys)
}

/// Whether `code` is a normal keyboard usage a single `0x51` entry may carry: the keyboard page up to F24
/// (`0x04..=0x73`) and the eight modifiers (`0xE0..=0xE7`). Reserved, error and vendor codes are refused.
#[must_use]
pub const fn is_normal_key(code: u8) -> bool {
    matches!(code, 0x04..=0x73 | 0xE0..=0xE7)
}

/// A checked canary: the image read, the image to send, and the offsets that differ. It can only be built
/// by [`plan`], so holding one means every check passed.
#[derive(Debug, Clone)]
pub struct CanaryPlan {
    slot: u8,
    active: u8,
    change: CanaryChange,
    original: Vec<u8>,
    image: Vec<u8>,
    changed: Vec<usize>,
    entries: Vec<EntryChange>,
    actuations: Vec<ActuationChange>,
    duals: Vec<DualChange>,
    releases: Vec<ReleaseChange>,
}

impl CanaryPlan {
    /// The 0-based slot written.
    #[must_use]
    pub const fn slot(&self) -> u8 {
        self.slot
    }

    /// The 0-based slot the user declared as running.
    #[must_use]
    pub const fn active(&self) -> u8 {
        self.active
    }

    #[must_use]
    pub const fn change(&self) -> &CanaryChange {
        &self.change
    }

    /// The region as it was read.
    #[must_use]
    pub fn original(&self) -> &[u8] {
        &self.original
    }

    /// The region to send.
    #[must_use]
    pub fn image(&self) -> &[u8] {
        &self.image
    }

    /// The offsets where [`Self::image`] differs from [`Self::original`].
    #[must_use]
    pub fn changed_offsets(&self) -> &[usize] {
        &self.changed
    }

    /// The binding entries the plan changes, in the order they were asked for.
    #[must_use]
    pub fn entries(&self) -> &[EntryChange] {
        &self.entries
    }

    /// The actuation points the plan changes, in the order they were asked for.
    #[must_use]
    pub fn actuations(&self) -> &[ActuationChange] {
        &self.actuations
    }

    /// The dual bindings the plan changes, in the order they were asked for.
    #[must_use]
    pub fn duals(&self) -> &[DualChange] {
        &self.duals
    }

    /// The Rapid Trigger changes of the plan, in the order they were asked for.
    #[must_use]
    pub fn releases(&self) -> &[ReleaseChange] {
        &self.releases
    }

    /// The frames that carry [`Self::image`]: GG's geometry, ending at the commit, without deploy.
    ///
    /// # Errors
    ///
    /// The refusals of [`restore_write_plan`]; a plan that passed [`plan`] does not hit them.
    pub fn write_plan(&self) -> Result<OnboardWritePlan> {
        restore_write_plan(self.slot, &self.image)
    }
}

/// Check that an image read from the keyboard is one this path can build on.
fn check_read(image: &ProfileImage, slot: u8) -> Result<()> {
    if image.product_id != Some(APEX_PRO_2024) {
        return Err(Error::Profile(format!(
            "the canary runs on the Apex Pro 2024 (0x1640) only, not on {:?}",
            image.product_id
        )));
    }
    if image.firmware.as_deref() != Some(CANARY_FIRMWARE) {
        return Err(Error::Profile(format!(
            "the canary was qualified against firmware {CANARY_FIRMWARE}; the keyboard answered {:?}",
            image.firmware
        )));
    }
    if image.profile_slot != slot {
        return Err(Error::Profile(format!(
            "the image is of slot {}, the canary targets slot {slot}",
            image.profile_slot
        )));
    }
    if image.data.len() != PROFILE_REGION_BYTES {
        return Err(Error::Profile(format!(
            "a complete {PROFILE_REGION_BYTES}-byte region is required, the read has {}; missing bytes are never \
             synthesized",
            image.data.len()
        )));
    }
    image.validate_raw_record_coverage()?;
    check_region(&image.data)
}

/// Schema `0x000F` and a valid CRC at `0x310C`.
fn check_region(data: &[u8]) -> Result<()> {
    if data.len() != PROFILE_REGION_BYTES {
        return Err(Error::Profile(format!(
            "a region is {PROFILE_REGION_BYTES} bytes, not {}",
            data.len()
        )));
    }
    if schema_of(data) != 0x000F {
        return Err(Error::Profile(format!(
            "the region is schema 0x{:04X}, the canary knows 0x000F only",
            schema_of(data)
        )));
    }
    let stored = stored_crc(data);
    let computed = compute_checksum(&data[..APEX_PRO_2024_CHECKSUM_OFFSET]);
    if stored != computed {
        return Err(Error::Profile(format!(
            "the region's CRC {stored:08X} does not match {computed:08X}: the read is not trusted"
        )));
    }
    Ok(())
}

fn stored_crc(data: &[u8]) -> u32 {
    let mut word = [0u8; 4];
    word.copy_from_slice(&data[APEX_PRO_2024_CHECKSUM_OFFSET..APEX_PRO_2024_CHECKSUM_OFFSET + 4]);
    u32::from_le_bytes(word)
}

/// The slot to write must not be the one running.
///
/// # Errors
///
/// When either slot is out of range or the two are the same.
pub fn ensure_target(slot: u8, active: u8) -> Result<()> {
    crate::devices::keyboards::protocol::macho::profile::validate_profile(slot)?;
    crate::devices::keyboards::protocol::macho::profile::validate_profile(active)?;
    if slot == active {
        return Err(Error::Profile(format!(
            "slot {slot} is the one running: the canary never writes the active slot"
        )));
    }
    Ok(())
}

/// The offset of the base-layer entry of the key `hid`.
///
/// # Errors
///
/// When the keyboard's key table has no slot for the key.
pub fn entry_offset(hid: u8) -> Result<usize> {
    let family = crate::devices::keyboards::mappings::Family::for_product(APEX_PRO_2024)
        .ok_or_else(|| Error::Profile("the key table of the Apex Pro 2024 is unavailable".to_string()))?;
    let slot = family
        .slot_of(hid)
        .ok_or_else(|| Error::Profile(format!("key 0x{hid:02X} has no slot on the Apex Pro 2024")))?;
    let offset = BASE_MAPPING_OFFSET + slot * ENTRY_LEN;
    if offset + ENTRY_LEN > APEX_PRO_2024_CHECKSUM_OFFSET {
        return Err(Error::Profile(format!(
            "key 0x{hid:02X} lands at {offset}, outside the payload"
        )));
    }
    Ok(offset)
}

/// Build a canary from two reads of the target slot.
///
/// # Errors
///
/// Every refusal of the checks this module describes: identity, completeness, the two reads disagreeing,
/// schema, CRC, the target being the active slot, a key without a slot, an entry that is not a single normal
/// key, a target that is not a normal key, a remap that changes nothing, and a diff outside the admitted
/// offsets.
pub fn plan(
    first: &ProfileImage,
    second: &ProfileImage,
    slot: u8,
    active: u8,
    change: CanaryChange,
) -> Result<CanaryPlan> {
    ensure_target(slot, active)?;
    let region = reproduced_region(first, second, slot)?;
    plan_region(region, slot, active, change)
}

/// Windows of a complete region read.
pub const REGION_PULLS: usize = 40;

/// Read a slot twice.
///
/// # Errors
///
/// Transfer errors.
pub async fn read_twice(keyboard: &dyn Keyboard, slot: u8) -> Result<(ProfileImage, ProfileImage)> {
    let first = keyboard.read_onboard_profile_region(slot, REGION_PULLS).await?;
    let second = keyboard.read_onboard_profile_region(slot, REGION_PULLS).await?;
    Ok((first, second))
}

/// The region of a slot, read twice and checked (see [`reproduced_region`]).
///
/// # Errors
///
/// Transfer errors and the refusals of the check.
pub async fn read_region(keyboard: &dyn Keyboard, slot: u8) -> Result<Vec<u8>> {
    let (first, second) = read_twice(keyboard, slot).await?;
    Ok(reproduced_region(&first, &second, slot)?.to_vec())
}

/// The region two reads of `slot` agree on, when both are complete, valid reads of the observed keyboard.
///
/// # Errors
///
/// Identity, completeness, schema or CRC failures of either read, or reads that differ.
pub fn reproduced_region<'a>(first: &'a ProfileImage, second: &ProfileImage, slot: u8) -> Result<&'a [u8]> {
    check_read(first, slot)?;
    check_read(second, slot)?;
    if first.data != second.data {
        return Err(Error::Profile(format!(
            "the two reads of slot {slot} differ: nothing is built on a read that cannot be reproduced"
        )));
    }
    Ok(&first.data)
}

/// Build a canary from a region already checked as a complete, reproduced read. Split out for tests on
/// recorded regions; [`plan`] is the entry point for a device.
///
/// # Errors
///
/// As [`plan`], less the read checks.
pub fn plan_region(original: &[u8], slot: u8, active: u8, change: CanaryChange) -> Result<CanaryPlan> {
    ensure_target(slot, active)?;
    check_region(original)?;
    let mut image = original.to_vec();
    let mut entries: Vec<EntryChange> = Vec::new();
    let mut admitted: Vec<usize> = Vec::new();
    let keyboard = MappingFunction::Keyboard.wire_byte();
    let strict = matches!(change, CanaryChange::Remap { .. });
    let pairs = change.pairs();
    let metas = change.metas();
    let actuation_sets = change.actuations();
    let dual_sets = change.duals();
    let release_sets = change.releases();
    if matches!(change, CanaryChange::Remaps { .. } | CanaryChange::Keys { .. })
        && pairs.is_empty()
        && metas.is_empty()
        && actuation_sets.is_empty()
        && dual_sets.is_empty()
        && release_sets.is_empty()
    {
        return Err(Error::Profile("no key to change".to_string()));
    }

    let mut seen = std::collections::HashSet::new();
    for KeyRemap { from, to } in pairs {
        if !seen.insert(from) {
            return Err(Error::Profile(format!("key 0x{from:02X} is asked for twice")));
        }
        let offset = entry_offset_checked(from)?;
        let mut before = [0u8; ENTRY_LEN];
        before.copy_from_slice(&original[offset..offset + ENTRY_LEN]);
        if before[0] != keyboard || !is_normal_key(before[1]) || before[2..] != [0, 0, 0] {
            return Err(Error::Profile(format!(
                "key 0x{from:02X} holds {}: only a single normal key binding (51 xx 00 00 00) was verified \
                 against GG",
                hex(&before)
            )));
        }
        if !is_normal_key(to) {
            return Err(Error::Profile(format!(
                "0x{to:02X} is not a normal keyboard usage (04..73, E0..E7)"
            )));
        }
        let after = [keyboard, to, 0, 0, 0];
        if before == after {
            if strict {
                return Err(Error::Profile(format!(
                    "key 0x{from:02X} already sends 0x{to:02X}: nothing to change (use the identity canary)"
                )));
            }
            continue;
        }
        image[offset..offset + ENTRY_LEN].copy_from_slice(&after);
        // Only the key-code byte of the entry may change: the function byte is 0x51 on both sides.
        admitted.push(offset + 1);
        entries.push(EntryChange {
            hid: from,
            meta: false,
            offset,
            before,
            after,
        });
    }

    let mut seen_meta = std::collections::HashSet::new();
    for MetaRemap { from, action } in metas {
        if !seen_meta.insert(from) {
            return Err(Error::Profile(format!(
                "the META action of key 0x{from:02X} is asked for twice"
            )));
        }
        if !is_normal_key(from) {
            return Err(Error::Profile(format!(
                "0x{from:02X} is not a normal key: its META action is left alone"
            )));
        }
        let offset = meta_entry_offset(from)?;
        let mut before = [0u8; ENTRY_LEN];
        before.copy_from_slice(&original[offset..offset + ENTRY_LEN]);
        if !meta_entry_editable(&before) {
            return Err(Error::Profile(format!(
                "key 0x{from:02X} holds the META entry {}: only an empty entry or a single normal or media key is \
                 rewritten",
                hex(&before)
            )));
        }
        let after = match action {
            // GG clears only the function byte and leaves the code behind.
            MetaAction::Clear => [0, before[1], before[2], before[3], before[4]],
            MetaAction::Key(code) if is_normal_key(code) => [keyboard, code, 0, 0, 0],
            MetaAction::Media(code) if MEDIA_CODES.contains(&code) => [MEDIA_FUNCTION, code, 0, 0, 0],
            MetaAction::Key(code) | MetaAction::Media(code) => {
                return Err(Error::Profile(format!(
                    "0x{code:02X} is not a normal key or one of GG's media keys"
                )));
            }
        };
        if before == after || before[0] == 0 && after[0] == 0 {
            continue;
        }
        image[offset..offset + ENTRY_LEN].copy_from_slice(&after);
        let bit = META_MAP_OFFSET + usize::from(from / 8);
        let mask = 1u8 << (from % 8);
        if after[0] == 0 {
            image[bit] &= !mask;
        } else {
            image[bit] |= mask;
        }
        // The function and code bytes of the entry may change, and the key's byte of the META map.
        admitted.extend([offset, offset + 1, bit]);
        entries.push(EntryChange {
            hid: from,
            meta: true,
            offset,
            before,
            after,
        });
    }
    let mut actuations: Vec<ActuationChange> = Vec::new();
    let mut seen_actuation = std::collections::HashSet::new();
    for ActuationSet { hid, actuation, reset } in actuation_sets {
        if !seen_actuation.insert(hid) {
            return Err(Error::Profile(format!(
                "the actuation point of key 0x{hid:02X} is asked for twice"
            )));
        }
        let index = actuation_index(hid)?;
        if !GG_ACTUATION_STEPS.contains(&(actuation, reset)) {
            return Err(Error::Profile(format!(
                "key 0x{hid:02X}: {actuation}/{reset} is not one of GG's actuation steps"
            )));
        }
        let (fire, rearm) = (HALL_H_OFFSET + index, HALL_L_OFFSET + index);
        let before = (original[fire], original[rearm]);
        let after = (actuation, reset);
        if before == after {
            continue;
        }
        image[fire] = actuation;
        image[rearm] = reset;
        admitted.extend([fire, rearm]);
        actuations.push(ActuationChange {
            hid,
            index,
            before,
            after,
        });
    }

    let mut duals: Vec<DualChange> = Vec::new();
    let mut seen_dual = std::collections::HashSet::new();
    for DualSet { hid, action, point } in dual_sets {
        if !seen_dual.insert(hid) {
            return Err(Error::Profile(format!(
                "the dual binding of key 0x{hid:02X} is asked for twice"
            )));
        }
        let index = second_point_index(hid)?;
        if action.is_some() && actuation_index(hid).is_err() {
            return Err(Error::Profile(format!(
                "key 0x{hid:02X}: a dual binding on this key has no GG capture yet"
            )));
        }
        let offset = SECOND_MAPPING_OFFSET + ENTRY_LEN * index;
        let mut before = [0u8; ENTRY_LEN];
        before.copy_from_slice(&original[offset..offset + ENTRY_LEN]);
        if !dual_entry_editable(&before) {
            return Err(Error::Profile(format!(
                "key 0x{hid:02X} holds the dual entry {}: only an empty entry or a media key is rewritten",
                hex(&before)
            )));
        }
        let after = match action {
            None => before,
            // GG clears only the function byte and leaves the code (and the second point) behind.
            Some(MetaAction::Clear) => [0, before[1], 0, 0, 0],
            Some(MetaAction::Media(code)) if MEDIA_CODES.contains(&code) => [MEDIA_FUNCTION, code, 0, 0, 0],
            Some(MetaAction::Key(code)) if is_normal_key(code) => [keyboard, code, 0, 0, 0],
            Some(MetaAction::Key(code) | MetaAction::Media(code)) => {
                return Err(Error::Profile(format!(
                    "0x{code:02X} is not a normal key or one of GG's media keys"
                )));
            }
        };
        let (fire, rearm) = (SECOND_H_OFFSET + index, SECOND_L_OFFSET + index);
        let point_before = (original[fire], original[rearm]);
        let point_after = point.unwrap_or(point_before);
        let off = (SECOND_ACTUATION_OFF, SECOND_ACTUATION_OFF);
        if point.is_some() && point_after != off && !GG_ACTUATION_STEPS.contains(&point_after) {
            return Err(Error::Profile(format!(
                "key 0x{hid:02X}: {}/{} is not one of GG's actuation steps",
                point_after.0, point_after.1
            )));
        }
        // GG never stores an active dual binding without a second point.
        if after[0] != 0 && point_after.0 == SECOND_ACTUATION_OFF {
            return Err(Error::Profile(format!(
                "key 0x{hid:02X}: a dual binding needs a second actuation point"
            )));
        }
        let entry_same = before == after || before[0] == 0 && after[0] == 0;
        if entry_same && point_before == point_after {
            continue;
        }
        if !entry_same {
            image[offset..offset + ENTRY_LEN].copy_from_slice(&after);
            admitted.extend([offset, offset + 1]);
        }
        image[fire] = point_after.0;
        image[rearm] = point_after.1;
        admitted.extend([fire, rearm]);
        duals.push(DualChange {
            hid,
            index,
            before,
            after: if entry_same { before } else { after },
            point_before,
            point_after,
        });
    }

    let mut releases: Vec<ReleaseChange> = Vec::new();
    let mut seen_release = std::collections::HashSet::new();
    for ReleaseSet { hid, rapid_trigger } in release_sets {
        if !seen_release.insert(hid) {
            return Err(Error::Profile(format!(
                "the Rapid Trigger of key 0x{hid:02X} is asked for twice"
            )));
        }
        // GG stores LWin's release mode (`RT.pcapng`), as its second point.
        let index = second_point_index(hid)?;
        let at = RELEASE_OFFSET + index;
        let before = original[at];
        if before != RELEASE_MODE_OFF && before != RELEASE_MODE_RAPID_TRIGGER {
            return Err(Error::Profile(format!(
                "key 0x{hid:02X} holds release mode {before}: GG only writes 0 and 2, so it is left alone"
            )));
        }
        let after = if rapid_trigger {
            RELEASE_MODE_RAPID_TRIGGER
        } else {
            RELEASE_MODE_OFF
        };
        if before == after {
            continue;
        }
        image[at] = after;
        admitted.push(at);
        releases.push(ReleaseChange {
            hid,
            index,
            before,
            after,
        });
    }

    let changed_any = !entries.is_empty() || !actuations.is_empty() || !duals.is_empty() || !releases.is_empty();
    if change != CanaryChange::Identity && !changed_any {
        return Err(Error::Profile(
            "every key already does what was asked: nothing to change".to_string(),
        ));
    }
    if changed_any {
        let crc = compute_checksum(&image[..APEX_PRO_2024_CHECKSUM_OFFSET]);
        image[APEX_PRO_2024_CHECKSUM_OFFSET..APEX_PRO_2024_CHECKSUM_OFFSET + 4].copy_from_slice(&crc.to_le_bytes());
        admitted.extend(APEX_PRO_2024_CHECKSUM_OFFSET..APEX_PRO_2024_CHECKSUM_OFFSET + 4);
    }

    let changed = diff_offsets(original, &image);
    if let Some(stray) = changed.iter().find(|offset| !admitted.contains(offset)) {
        return Err(Error::Profile(format!(
            "the planned image changes byte {stray:#06x}, which the canary does not admit"
        )));
    }
    if let Some(entry) = entries.iter().find(|entry| {
        !changed
            .iter()
            .any(|at| (entry.offset..entry.offset + ENTRY_LEN).contains(at))
    }) {
        return Err(Error::Profile(format!(
            "the planned change of key 0x{:02X} changes no byte of its entry",
            entry.hid
        )));
    }
    check_region(&image)?;
    // The frames must build; a plan that cannot travel is refused here, not at the keyboard.
    restore_write_plan(slot, &image)?;

    Ok(CanaryPlan {
        slot,
        active,
        change,
        original: original.to_vec(),
        image,
        changed,
        entries,
        actuations,
        duals,
        releases,
    })
}

fn entry_offset_checked(hid: u8) -> Result<usize> {
    if !is_normal_key(hid) {
        return Err(Error::Profile(format!(
            "0x{hid:02X} is not a normal key: META, OLED and media keys are never remapped by the canary"
        )));
    }
    entry_offset(hid)
}

/// The offsets where two equally long byte strings differ.
#[must_use]
pub fn diff_offsets(a: &[u8], b: &[u8]) -> Vec<usize> {
    a.iter()
        .zip(b)
        .enumerate()
        .filter_map(|(offset, (x, y))| (x != y).then_some(offset))
        .collect()
}

/// Compare the region read after the write with the image that was sent.
///
/// # Errors
///
/// When the read is not a complete, valid region of the slot, or differs in any byte.
pub fn verify_readback(plan: &CanaryPlan, first: &ProfileImage, second: &ProfileImage) -> Result<()> {
    matches_sent(&plan.image, plan.slot, first).map_err(|e| Error::Profile(format!("first read-back: {e}")))?;
    matches_sent(&plan.image, plan.slot, second).map_err(|e| Error::Profile(format!("second read-back: {e}")))
}

/// Whether one read of `slot` is a complete, valid read equal to `sent` in every byte.
///
/// A single read never verifies a write: callers require two consecutive reads that both pass.
///
/// # Errors
///
/// An invalid read, or one that differs from `sent`.
pub fn matches_sent(sent: &[u8], slot: u8, read: &ProfileImage) -> Result<()> {
    if read.data.len() == sent.len() {
        let differences = diff_offsets(sent, &read.data);
        if let Some(offset) = differences.first() {
            return Err(Error::Profile(format!(
                "differs from the image sent in {} byte(s), first at {offset:#06x}",
                differences.len()
            )));
        }
    }
    check_read(read, slot)
}

/// What the journal keeps of a canary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CanaryRecord {
    pub format: String,
    pub created: String,
    pub product_id: u16,
    pub firmware: String,
    /// The 0-based slot written.
    pub slot: u8,
    /// The 0-based slot that was running.
    pub active: u8,
    pub change: CanaryChange,
    pub original_sha256: String,
    pub image_sha256: String,
    /// SHA-256 of the active slot's region at planning time: deploying back to it is allowed while it still
    /// holds those bytes.
    pub active_sha256: String,
    pub changed_offsets: Vec<usize>,
    /// What happened, in order: `planned`, `written`, `verified`, or the error that stopped it.
    pub events: Vec<String>,
    /// True only once the read-back matched the image sent.
    pub verified: bool,
}

impl CanaryRecord {
    #[must_use]
    pub fn new(plan: &CanaryPlan, firmware: &str, active_region: &[u8]) -> Self {
        Self {
            format: JOURNAL_FORMAT.to_string(),
            created: chrono::Utc::now().to_rfc3339(),
            product_id: APEX_PRO_2024,
            firmware: firmware.to_string(),
            slot: plan.slot,
            active: plan.active,
            change: plan.change.clone(),
            original_sha256: sha256_hex(&plan.original),
            image_sha256: sha256_hex(&plan.image),
            active_sha256: sha256_hex(active_region),
            changed_offsets: plan.changed.clone(),
            events: vec!["planned".to_string()],
            verified: false,
        }
    }
}

/// A journal directory: the record plus the original, sent and read-back regions.
#[derive(Debug, Clone)]
pub struct Journal {
    dir: PathBuf,
}

impl Journal {
    /// The default parent: `<local data>/OpenGG/canary`.
    #[must_use]
    pub fn default_parent() -> PathBuf {
        directories::BaseDirs::new()
            .map(|dirs| dirs.data_local_dir().to_path_buf())
            .unwrap_or_else(std::env::temp_dir)
            .join("OpenGG")
            .join("canary")
    }

    /// Create a fresh directory under `parent` and write the planned state into it. An existing directory
    /// is never reused.
    ///
    /// # Errors
    ///
    /// File system errors.
    pub fn create(parent: &Path, plan: &CanaryPlan, record: &CanaryRecord) -> Result<Self> {
        std::fs::create_dir_all(parent)?;
        let stamp = chrono::Utc::now().format("%Y%m%d-%H%M%S");
        let mut dir = None;
        for n in 0..100u8 {
            let candidate = parent.join(format!("{stamp}-config{}-{n:02}", plan.slot + 1));
            if std::fs::create_dir(&candidate).is_ok() {
                dir = Some(candidate);
                break;
            }
        }
        let dir = dir.ok_or_else(|| Error::Other("no free canary journal directory".to_string()))?;
        let journal = Self { dir };
        crate::fs_utils::secure_write(journal.dir.join("original.bin"), &plan.original)?;
        crate::fs_utils::secure_write(journal.dir.join("image.bin"), &plan.image)?;
        journal.save(record)?;
        Ok(journal)
    }

    #[must_use]
    pub fn open(dir: &Path) -> Self {
        Self { dir: dir.to_path_buf() }
    }

    #[must_use]
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// # Errors
    ///
    /// File system and serialization errors.
    pub fn save(&self, record: &CanaryRecord) -> Result<()> {
        let text = serde_json::to_string_pretty(record).map_err(|e| Error::Other(e.to_string()))?;
        crate::fs_utils::secure_write(self.dir.join(RECORD_NAME), text)
    }

    /// Keep one read-back, numbered in the order it was taken (`readback-1.bin`, …). Nothing is overwritten.
    ///
    /// # Errors
    ///
    /// File system errors.
    pub fn save_readback(&self, data: &[u8]) -> Result<PathBuf> {
        for n in 1..1000u16 {
            let path = self.dir.join(format!("readback-{n}.bin"));
            if !path.exists() {
                crate::fs_utils::secure_write(&path, data)?;
                return Ok(path);
            }
        }
        Err(Error::Other("too many read-backs in one journal".to_string()))
    }

    /// The image the canary sent, checked against the record's SHA-256.
    ///
    /// # Errors
    ///
    /// A missing file or one whose hash differs from the record.
    pub fn sent_image(&self, record: &CanaryRecord) -> Result<Vec<u8>> {
        let image = std::fs::read(self.dir.join("image.bin"))?;
        if sha256_hex(&image) != record.image_sha256 {
            return Err(Error::Profile(format!(
                "{} does not hash to the image the record names",
                self.dir.join("image.bin").display()
            )));
        }
        Ok(image)
    }

    /// # Errors
    ///
    /// A missing or unreadable record, or one of another format.
    pub fn load(&self) -> Result<CanaryRecord> {
        let text = std::fs::read_to_string(self.dir.join(RECORD_NAME))?;
        let record: CanaryRecord = serde_json::from_str(&text).map_err(|e| Error::Other(e.to_string()))?;
        if record.format != JOURNAL_FORMAT {
            return Err(Error::Profile(format!(
                "{} is not a canary journal of format {JOURNAL_FORMAT}",
                self.dir.display()
            )));
        }
        Ok(record)
    }
}

/// Permission to deploy one slot. Only [`deploy_proof`] builds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeployProof {
    slot: u8,
}

impl DeployProof {
    #[must_use]
    pub const fn slot(&self) -> u8 {
        self.slot
    }
}

/// Allow switching the keyboard to `slot` when two fresh reads of it agree and hold a complete schema `0x000F`
/// region with a valid CRC, on the firmware the canary was qualified on. This is the bar the keyboard's own
/// config key meets: the firmware loads whatever valid slot it is switched to. It says nothing about who wrote
/// the slot, so it never follows a write that was not verified: [`crate::devices::keyboards::apex_pro::gen3::session`]
/// switches to a written slot only through [`deploy_proof`].
///
/// # Errors
///
/// An invalid read, or two reads that disagree.
pub fn switch_proof(first: &ProfileImage, second: &ProfileImage, slot: u8) -> Result<DeployProof> {
    reproduced_region(first, second, slot)?;
    Ok(DeployProof { slot })
}

/// Allow deploying `slot` when it is the canary's verified slot or the slot that was running, and two fresh
/// reads of it hold exactly the bytes the journal recorded for it.
///
/// # Errors
///
/// An unverified journal, a slot the journal does not cover, an invalid read, two reads that disagree, or
/// contents that differ from the journal.
pub fn deploy_proof(
    record: &CanaryRecord,
    slot: u8,
    first: &ProfileImage,
    second: &ProfileImage,
) -> Result<DeployProof> {
    if record.format != JOURNAL_FORMAT || record.product_id != APEX_PRO_2024 {
        return Err(Error::Profile("the journal is not an Apex Pro 2024 canary".to_string()));
    }
    let expected = if slot == record.slot {
        if !record.verified {
            return Err(Error::Profile(
                "the canary slot was never verified by read-back: it is not deployed".to_string(),
            ));
        }
        &record.image_sha256
    } else if slot == record.active {
        &record.active_sha256
    } else {
        return Err(Error::Profile(format!(
            "slot {slot} is neither the canary slot ({}) nor the slot that was running ({})",
            record.slot, record.active
        )));
    };
    let actual = sha256_hex(reproduced_region(first, second, slot)?);
    if &actual != expected {
        return Err(Error::Profile(format!(
            "slot {slot} holds {actual}, the journal recorded {expected}: not deployed"
        )));
    }
    Ok(DeployProof { slot })
}

/// Bytes as spaced upper-case hex, as the journals and the CLI print them.
#[must_use]
pub fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::keyboards::protocol::macho::profile::{
        ChunkRecord, DEVICE_RESOURCE_BUFFER_LEN, PAYLOAD_READ_LEN, READS_PER_PULL, ReadReply, profile_file_id,
    };

    const RSHIFT: u8 = 0xE5;
    const PRINT_SCREEN: u8 = 0x46;

    #[test]
    fn the_layout_answer_is_gg_s() {
        // `apex-identificazione.pcapng`: GG's `f4` on a board stored as ISO / UK.
        let mut reply = vec![0x01, 0x03];
        reply.resize(64, 0);
        assert_eq!(
            BoardLayout::from_reply(&reply),
            Some(BoardLayout {
                layout_id: 1,
                region_id: 3
            })
        );
        // The firmware version, still queued, is not an answer.
        assert_eq!(BoardLayout::from_reply(b"4.16.8\0\0"), None);
        assert_eq!(BoardLayout::from_reply(&[0x01]), None);
        assert_eq!(BoardLayout::from_reply(&[0x85, 0x01, 0x00]), None);
        assert_eq!(BoardLayout::from_reply(&[0x01, 0x03, 0x07]), None);
    }

    #[test]
    fn every_key_is_the_keys_of_the_layout() {
        let count = |layout: BoardLayout| (0..=u8::MAX).filter(|hid| layout.in_all(*hid)).count();
        // GG's 61 on ISO; on ANSI the two ISO keys go and the backslash key comes back.
        assert_eq!(
            count(BoardLayout {
                layout_id: 1,
                region_id: 3
            }),
            61
        );
        assert_eq!(count(ANSI), 60);
        assert!(ANSI.in_all(0x31) && !ANSI.in_all(0x32) && !ANSI.in_all(0x64));
        assert!(!ANSI.in_all(0xE3), "LWin is never written");
    }

    /// A synthetic schema `0x000F` region whose base table holds every key's own code.
    fn region() -> Vec<u8> {
        let family = crate::devices::keyboards::mappings::Family::for_product(APEX_PRO_2024).unwrap();
        let mut data = vec![0u8; PROFILE_REGION_BYTES];
        data[..2].copy_from_slice(&0x000Fu16.to_le_bytes());
        for hid in 0..=u8::MAX {
            if let Some(slot) = family.slot_of(hid) {
                let at = BASE_MAPPING_OFFSET + slot * ENTRY_LEN;
                data[at] = 0x51;
                data[at + 1] = hid;
            }
        }
        // A tail past the payload must survive untouched.
        data[0x4000] = 0xAA;
        let crc = compute_checksum(&data[..APEX_PRO_2024_CHECKSUM_OFFSET]);
        data[APEX_PRO_2024_CHECKSUM_OFFSET..APEX_PRO_2024_CHECKSUM_OFFSET + 4].copy_from_slice(&crc.to_le_bytes());
        data
    }

    /// An image as a complete raw read of `data` would assemble it: one record per pull, every read whole.
    fn image_of(data: &[u8], slot: u8) -> ProfileImage {
        let chunks = (0..data.len() / DEVICE_RESOURCE_BUFFER_LEN)
            .map(|index| {
                let base = index * DEVICE_RESOURCE_BUFFER_LEN;
                ChunkRecord {
                    index,
                    fs_id: profile_file_id(slot),
                    file_offset: base as u32,
                    ack_report_id: 0x01,
                    ack_hex: "01 00".to_string(),
                    reads: (0..READS_PER_PULL)
                        .map(|read| {
                            let start = base + read * PAYLOAD_READ_LEN;
                            let bytes = data[start..start + PAYLOAD_READ_LEN].to_vec();
                            ReadReply {
                                report_id: 0x03,
                                reserved: 0,
                                header: false,
                                offset: (read * PAYLOAD_READ_LEN) as u16,
                                size: PAYLOAD_READ_LEN as u16,
                                all_zero: bytes.iter().all(|b| *b == 0),
                                all_ff: bytes.starts_with(&[0xFF; 4]),
                                data: bytes,
                            }
                        })
                        .collect(),
                }
            })
            .collect();
        let mut image = ProfileImage::assemble_raw_with_len(slot, chunks, data.len()).expect("assembles");
        image.product_id = Some(APEX_PRO_2024);
        image.firmware = Some(CANARY_FIRMWARE.to_string());
        image
    }

    #[test]
    fn rshift_entry_is_where_gg_wrote_it() {
        assert_eq!(entry_offset(RSHIFT).unwrap(), 0x258);
    }

    #[test]
    fn identity_changes_nothing() {
        let data = region();
        let plan = plan_region(&data, 4, 0, CanaryChange::Identity).unwrap();
        assert_eq!(plan.image(), &data[..]);
        assert!(plan.changed_offsets().is_empty());
        assert_eq!(plan.write_plan().unwrap().frames.len(), 122);
    }

    #[test]
    fn remap_changes_one_code_and_the_crc() {
        let data = region();
        let plan = plan_region(
            &data,
            4,
            0,
            CanaryChange::Remap {
                from: RSHIFT,
                to: PRINT_SCREEN,
            },
        )
        .unwrap();
        let mut expected = vec![0x259];
        expected.extend(0x310C..0x3110);
        assert_eq!(plan.changed_offsets(), &expected[..]);
        assert_eq!(plan.image()[0x258..0x25D], [0x51, PRINT_SCREEN, 0, 0, 0]);
        assert_eq!(plan.image()[0x4000], 0xAA, "the tail survives");
        assert!(check_region(plan.image()).is_ok());
        assert_eq!(
            plan.entries(),
            &[EntryChange {
                hid: RSHIFT,
                meta: false,
                offset: 0x258,
                before: [0x51, RSHIFT, 0, 0, 0],
                after: [0x51, PRINT_SCREEN, 0, 0, 0],
            }]
        );
    }

    #[test]
    fn remap_back_restores_the_original_bytes() {
        let data = region();
        let there = plan_region(
            &data,
            4,
            0,
            CanaryChange::Remap {
                from: RSHIFT,
                to: PRINT_SCREEN,
            },
        )
        .unwrap();
        let back = plan_region(
            there.image(),
            4,
            0,
            CanaryChange::Remap {
                from: RSHIFT,
                to: RSHIFT,
            },
        )
        .unwrap();
        assert_eq!(back.image(), &data[..]);
    }

    #[test]
    fn several_keys_change_in_one_plan() {
        const CAPS: u8 = 0x39;
        const ESC: u8 = 0x29;
        let data = region();
        let keys = vec![
            KeyRemap {
                from: RSHIFT,
                to: PRINT_SCREEN,
            },
            KeyRemap { from: CAPS, to: ESC },
            // Already sends itself: skipped, not refused.
            KeyRemap { from: 0x04, to: 0x04 },
        ];
        let plan = plan_region(&data, 4, 0, CanaryChange::Remaps { keys }).unwrap();
        assert_eq!(plan.entries().len(), 2);
        let mut expected = vec![entry_offset(CAPS).unwrap() + 1, 0x259];
        expected.sort_unstable();
        expected.extend(0x310C..0x3110);
        assert_eq!(plan.changed_offsets(), &expected[..]);
        assert!(check_region(plan.image()).is_ok());
    }

    #[test]
    fn a_set_that_changes_nothing_or_repeats_a_key_is_refused() {
        let data = region();
        let same = vec![KeyRemap {
            from: RSHIFT,
            to: RSHIFT,
        }];
        assert!(plan_region(&data, 4, 0, CanaryChange::Remaps { keys: same }).is_err());
        assert!(plan_region(&data, 4, 0, CanaryChange::Remaps { keys: Vec::new() }).is_err());
        let twice = vec![
            KeyRemap {
                from: RSHIFT,
                to: PRINT_SCREEN,
            },
            KeyRemap { from: RSHIFT, to: 0x04 },
        ];
        assert!(plan_region(&data, 4, 0, CanaryChange::Remaps { keys: twice }).is_err());
    }

    #[test]
    fn base_bindings_report_what_the_region_holds() {
        let data = region();
        let plan = plan_region(
            &data,
            4,
            0,
            CanaryChange::Remap {
                from: RSHIFT,
                to: PRINT_SCREEN,
            },
        )
        .unwrap();
        let keys = base_bindings(plan.image()).unwrap();
        let rshift = keys.iter().find(|key| key.hid == RSHIFT).unwrap();
        assert_eq!(
            (rshift.function, rshift.codes, rshift.editable),
            (0x51, [PRINT_SCREEN, 0, 0, 0], true)
        );
        assert!(keys.iter().all(|key| entry_offset(key.hid).is_ok()));
    }

    #[test]
    fn the_active_slot_is_refused() {
        let data = region();
        assert!(plan_region(&data, 0, 0, CanaryChange::Identity).is_err());
        assert!(plan_region(&data, 5, 0, CanaryChange::Identity).is_err());
    }

    #[test]
    fn non_normal_entries_and_targets_are_refused() {
        let mut data = region();
        let at = entry_offset(RSHIFT).unwrap();
        // A macro or consumer binding on the source key.
        data[at] = 0x52;
        let crc = compute_checksum(&data[..APEX_PRO_2024_CHECKSUM_OFFSET]);
        data[APEX_PRO_2024_CHECKSUM_OFFSET..APEX_PRO_2024_CHECKSUM_OFFSET + 4].copy_from_slice(&crc.to_le_bytes());
        assert!(
            plan_region(
                &data,
                4,
                0,
                CanaryChange::Remap {
                    from: RSHIFT,
                    to: PRINT_SCREEN
                }
            )
            .is_err()
        );

        let data = region();
        for to in [0x00, 0x01, 0x03, 0x74, 0xA5, 0xE8, 0xFF] {
            assert!(
                plan_region(&data, 4, 0, CanaryChange::Remap { from: RSHIFT, to }).is_err(),
                "{to:#x}"
            );
        }
        for from in [0x00, 0x03, 0xF0] {
            assert!(
                plan_region(&data, 4, 0, CanaryChange::Remap { from, to: PRINT_SCREEN }).is_err(),
                "{from:#x}"
            );
        }
        assert!(
            plan_region(
                &data,
                4,
                0,
                CanaryChange::Remap {
                    from: RSHIFT,
                    to: RSHIFT
                }
            )
            .is_err()
        );
    }

    #[test]
    fn a_bad_crc_or_schema_is_refused() {
        let mut data = region();
        data[0x100] ^= 1;
        assert!(plan_region(&data, 4, 0, CanaryChange::Identity).is_err());
        let mut data = region();
        data[0] = 0x0E;
        assert!(plan_region(&data, 4, 0, CanaryChange::Identity).is_err());
        assert!(plan_region(&region()[..PROFILE_REGION_BYTES - 1], 4, 0, CanaryChange::Identity).is_err());
    }

    #[test]
    fn reads_must_agree_and_match_identity() {
        let data = region();
        let first = image_of(&data, 4);
        assert!(plan(&first, &first.clone(), 4, 0, CanaryChange::Identity).is_ok());

        let mut other = data.clone();
        other[0x4000] = 0xBB;
        assert!(plan(&first, &image_of(&other, 4), 4, 0, CanaryChange::Identity).is_err());

        let mut wrong = first.clone();
        wrong.firmware = Some("4.16.6".to_string());
        assert!(plan(&wrong, &wrong.clone(), 4, 0, CanaryChange::Identity).is_err());

        let mut wrong = first.clone();
        wrong.product_id = Some(0x1612);
        assert!(plan(&wrong, &wrong.clone(), 4, 0, CanaryChange::Identity).is_err());

        let wrong = image_of(&data, 3);
        assert!(plan(&wrong, &wrong.clone(), 4, 0, CanaryChange::Identity).is_err());

        let mut short = first.clone();
        short.chunks.pop();
        assert!(plan(&short, &short.clone(), 4, 0, CanaryChange::Identity).is_err());
    }

    #[test]
    fn readback_must_match_every_byte() {
        let data = region();
        let plan = plan_region(
            &data,
            4,
            0,
            CanaryChange::Remap {
                from: RSHIFT,
                to: PRINT_SCREEN,
            },
        )
        .unwrap();
        let good = image_of(plan.image(), 4);
        assert!(verify_readback(&plan, &good, &good.clone()).is_ok());
        let old = image_of(&data, 4);
        assert!(
            verify_readback(&plan, &old, &old.clone()).is_err(),
            "the old content is not a read-back"
        );
        let mut torn = plan.image().to_vec();
        torn[0x5000] ^= 1;
        let torn = image_of(&torn, 4);
        assert!(verify_readback(&plan, &good, &torn).is_err());
    }

    #[test]
    fn deploy_needs_a_verified_journal_and_matching_contents() {
        let data = region();
        let active = region();
        let plan = plan_region(
            &data,
            4,
            0,
            CanaryChange::Remap {
                from: RSHIFT,
                to: PRINT_SCREEN,
            },
        )
        .unwrap();
        let mut record = CanaryRecord::new(&plan, CANARY_FIRMWARE, &active);
        let written = image_of(plan.image(), 4);

        assert!(
            deploy_proof(&record, 4, &written, &written.clone()).is_err(),
            "unverified"
        );
        record.verified = true;
        assert_eq!(deploy_proof(&record, 4, &written, &written.clone()).unwrap().slot(), 4);

        let stale = image_of(&data, 4);
        assert!(
            deploy_proof(&record, 4, &stale, &stale.clone()).is_err(),
            "contents changed"
        );

        let running = image_of(&active, 0);
        assert_eq!(deploy_proof(&record, 0, &running, &running.clone()).unwrap().slot(), 0);
        let mut changed = active.clone();
        changed[0x4001] = 1;
        let changed = image_of(&changed, 0);
        assert!(deploy_proof(&record, 0, &changed, &changed.clone()).is_err());

        let other = image_of(&data, 2);
        assert!(
            deploy_proof(&record, 2, &other, &other.clone()).is_err(),
            "slot not covered"
        );
    }

    #[test]
    fn switching_needs_two_agreeing_valid_reads() {
        let data = region();
        let good = image_of(&data, 2);
        assert_eq!(switch_proof(&good, &good.clone(), 2).unwrap().slot(), 2);
        assert!(switch_proof(&good, &good.clone(), 3).is_err(), "wrong slot");
        let mut bad = data.clone();
        bad[0x100] ^= 1;
        let bad = image_of(&bad, 2);
        assert!(switch_proof(&bad, &bad.clone(), 2).is_err(), "bad CRC");
        assert!(switch_proof(&good, &bad, 2).is_err(), "reads differ");
    }

    #[test]
    fn meta_play_pause_on_rshift_matches_gg() {
        let data = region();
        let set = CanaryChange::Keys {
            release: Vec::new(),
            dual: Vec::new(),
            base: Vec::new(),
            meta: vec![MetaRemap {
                from: RSHIFT,
                action: MetaAction::Media(0xCD),
            }],
            actuation: Vec::new(),
        };
        let plan = plan_region(&data, 4, 0, set).unwrap();
        // GG's capture: entry 1600 = 61 cd 00 00 00, byte 70 gains bit 0x20, and the CRC.
        let mut expected = vec![70, 1600, 1601];
        expected.extend(0x310C..0x3110);
        assert_eq!(plan.changed_offsets(), &expected[..]);
        assert_eq!(&plan.image()[1600..1605], &[0x61, 0xCD, 0, 0, 0]);
        assert_eq!(plan.image()[70] & 0x20, 0x20);

        let clear = CanaryChange::Keys {
            release: Vec::new(),
            dual: Vec::new(),
            base: Vec::new(),
            meta: vec![MetaRemap {
                from: RSHIFT,
                action: MetaAction::Clear,
            }],
            actuation: Vec::new(),
        };
        let cleared = plan_region(plan.image(), 4, 0, clear).unwrap();
        // GG's reset: the function byte only, the code stays; the bit goes.
        assert_eq!(&cleared.image()[1600..1605], &[0, 0xCD, 0, 0, 0]);
        assert_eq!(cleared.image()[70] & 0x20, 0);
        let mut expected = vec![70, 1600];
        expected.extend(0x310C..0x3110);
        assert_eq!(cleared.changed_offsets(), &expected[..]);
    }

    #[test]
    fn meta_refuses_gg_actions_and_unknown_codes() {
        let mut data = region();
        let at = meta_entry_offset(0x3A).unwrap();
        data[at..at + 5].copy_from_slice(&[0x62, 0x01, 0, 0, 0]);
        let crc = compute_checksum(&data[..APEX_PRO_2024_CHECKSUM_OFFSET]);
        data[APEX_PRO_2024_CHECKSUM_OFFSET..APEX_PRO_2024_CHECKSUM_OFFSET + 4].copy_from_slice(&crc.to_le_bytes());
        let over_gg = CanaryChange::Keys {
            release: Vec::new(),
            dual: Vec::new(),
            base: Vec::new(),
            meta: vec![MetaRemap {
                from: 0x3A,
                action: MetaAction::Media(0xCD),
            }],
            actuation: Vec::new(),
        };
        assert!(plan_region(&data, 4, 0, over_gg).is_err());
        let unknown = CanaryChange::Keys {
            release: Vec::new(),
            dual: Vec::new(),
            base: Vec::new(),
            meta: vec![MetaRemap {
                from: RSHIFT,
                action: MetaAction::Media(0x30),
            }],
            actuation: Vec::new(),
        };
        assert!(plan_region(&data, 4, 0, unknown).is_err());
        let nothing = CanaryChange::Keys {
            release: Vec::new(),
            dual: Vec::new(),
            base: Vec::new(),
            meta: vec![MetaRemap {
                from: RSHIFT,
                action: MetaAction::Clear,
            }],
            actuation: Vec::new(),
        };
        assert!(
            plan_region(&data, 4, 0, nothing).is_err(),
            "clearing an empty entry changes nothing"
        );
    }

    fn release(keys: &[u8], rapid_trigger: bool) -> CanaryChange {
        CanaryChange::Keys {
            release: keys.iter().map(|&hid| ReleaseSet { hid, rapid_trigger }).collect(),
            dual: Vec::new(),
            base: Vec::new(),
            meta: Vec::new(),
            actuation: Vec::new(),
        }
    }

    #[test]
    fn rapid_trigger_on_every_key_matches_gg() {
        let data = region();
        // GG's "every key" on an ANSI board (`RT.pcapng`): 61 keys, LWin included, 0x32 0x64 and JIS left alone.
        let every: Vec<u8> = (0..=u8::MAX).filter(|&hid| ANSI.in_all_second(hid)).collect();
        assert_eq!(every.len(), 61);
        assert!(every.contains(&0xE3));
        let on = plan_region(&data, 4, 0, release(&every, true)).unwrap();
        let mut expected: Vec<usize> = every
            .iter()
            .map(|&hid| RELEASE_OFFSET + second_point_index(hid).unwrap())
            .collect();
        expected.sort_unstable();
        expected.extend(0x310C..0x3110);
        assert_eq!(on.changed_offsets(), &expected[..]);
        assert!(
            expected[..61]
                .iter()
                .all(|&at| on.image()[at] == RELEASE_MODE_RAPID_TRIGGER)
        );
        assert_eq!(on.releases().len(), 61);

        // And back: GG writes 00 again, nothing else.
        let off = plan_region(on.image(), 4, 0, release(&every, false)).unwrap();
        assert_eq!(off.image()[..0x310C], data[..0x310C]);
        assert!(
            plan_region(&data, 4, 0, release(&[0x04], false)).is_err(),
            "already off"
        );
    }

    #[test]
    fn rapid_trigger_refuses_what_gg_never_writes() {
        let mut data = region();
        data[RELEASE_OFFSET + second_point_index(0x04).unwrap()] = 4;
        let crc = compute_checksum(&data[..APEX_PRO_2024_CHECKSUM_OFFSET]);
        data[APEX_PRO_2024_CHECKSUM_OFFSET..APEX_PRO_2024_CHECKSUM_OFFSET + 4].copy_from_slice(&crc.to_le_bytes());
        assert!(
            plan_region(&data, 4, 0, release(&[0x04], true)).is_err(),
            "mode 4 is not GG's"
        );
        assert!(
            plan_region(&data, 4, 0, release(&[0x29], true)).is_err(),
            "Esc has no analog switch"
        );
        assert!(
            plan_region(&data, 4, 0, release(&[0x05, 0x05], true)).is_err(),
            "asked twice"
        );
    }

    fn actuation(hid: u8, actuation: u8, reset: u8) -> CanaryChange {
        CanaryChange::Keys {
            release: Vec::new(),
            dual: Vec::new(),
            base: Vec::new(),
            meta: Vec::new(),
            actuation: vec![ActuationSet { hid, actuation, reset }],
        }
    }

    #[test]
    fn actuation_of_a_writes_its_two_bytes_as_gg() {
        let mut data = region();
        for index in 0..ANALOG_COUNT {
            data[HALL_H_OFFSET + index] = 46;
            data[HALL_L_OFFSET + index] = 42;
        }
        let crc = compute_checksum(&data[..APEX_PRO_2024_CHECKSUM_OFFSET]);
        data[APEX_PRO_2024_CHECKSUM_OFFSET..APEX_PRO_2024_CHECKSUM_OFFSET + 4].copy_from_slice(&crc.to_le_bytes());
        let plan = plan_region(&data, 4, 0, actuation(0x04, 128, 118)).unwrap();
        // GG's capture: 0x0964 (2404) 2e -> 80 and 0x09aa (2474) 2a -> 76, and the CRC.
        let mut expected = vec![2404, 2474];
        expected.extend(0x310C..0x3110);
        assert_eq!(plan.changed_offsets(), &expected[..]);
        assert_eq!((plan.image()[2404], plan.image()[2474]), (0x80, 0x76));
        assert_eq!(plan.actuations()[0].before, (46, 42));

        assert!(
            plan_region(&data, 4, 0, actuation(0x04, 46, 42)).is_err(),
            "already there"
        );
        assert!(
            plan_region(&data, 4, 0, actuation(0x04, 100, 90)).is_err(),
            "not one of GG's steps"
        );
        assert!(
            plan_region(&data, 4, 0, actuation(0xE3, 128, 118)).is_err(),
            "LWin is never stored by GG"
        );
        assert!(
            plan_region(&data, 4, 0, actuation(0x3A, 128, 118)).is_err(),
            "F1 has no analog switch"
        );
    }

    fn dual(hid: u8, action: Option<MetaAction>, point: Option<(u8, u8)>) -> CanaryChange {
        CanaryChange::Keys {
            release: Vec::new(),
            base: Vec::new(),
            meta: Vec::new(),
            actuation: Vec::new(),
            dual: vec![DualSet { hid, action, point }],
        }
    }

    #[test]
    fn dual_binding_writes_gg_s_bytes() {
        let mut data = region();
        for index in 0..ANALOG_COUNT {
            data[SECOND_H_OFFSET + index] = SECOND_ACTUATION_OFF;
            data[SECOND_L_OFFSET + index] = SECOND_ACTUATION_OFF;
        }
        let crc = compute_checksum(&data[..APEX_PRO_2024_CHECKSUM_OFFSET]);
        data[APEX_PRO_2024_CHECKSUM_OFFSET..APEX_PRO_2024_CHECKSUM_OFFSET + 4].copy_from_slice(&crc.to_le_bytes());
        let mute = Some(MetaAction::Media(0xE2));

        // `C.pcapng`: RShift (analog index 55) -> Mute at 4.0 mm: entry 1000/1001, point 2572/2642, CRC.
        let set = plan_region(&data, 4, 0, dual(RSHIFT, mute, Some((215, 201)))).unwrap();
        let mut expected = vec![1000, 1001, 2572, 2642];
        expected.extend(0x310C..0x3110);
        assert_eq!(set.changed_offsets(), &expected[..]);
        assert_eq!(&set.image()[1000..1005], &[0x61, 0xE2, 0, 0, 0]);
        assert_eq!((set.image()[2572], set.image()[2642]), (215, 201));

        // `E.pcapng`: only the point moves.
        let moved = plan_region(set.image(), 4, 0, dual(RSHIFT, None, Some((55, 50)))).unwrap();
        let mut expected = vec![2572, 2642];
        expected.extend(0x310C..0x3110);
        assert_eq!(moved.changed_offsets(), &expected[..]);

        // `D.pcapng`: clearing writes the function byte only; code and point stay.
        let cleared = plan_region(set.image(), 4, 0, dual(RSHIFT, Some(MetaAction::Clear), None)).unwrap();
        let mut expected = vec![1000];
        expected.extend(0x310C..0x3110);
        assert_eq!(cleared.changed_offsets(), &expected[..]);
        assert_eq!((cleared.image()[2572], cleared.image()[2642]), (215, 201));

        assert!(
            plan_region(&data, 4, 0, dual(RSHIFT, mute, None)).is_err(),
            "no second point"
        );
        assert!(
            plan_region(set.image(), 4, 0, dual(RSHIFT, None, Some((255, 255)))).is_err(),
            "an active binding keeps its point"
        );
        let key = plan_region(set.image(), 4, 0, dual(RSHIFT, Some(MetaAction::Key(0x05)), None)).unwrap();
        assert_eq!(&key.image()[1000..1005], &[0x51, 0x05, 0, 0, 0]);
        assert!(
            plan_region(&data, 4, 0, dual(RSHIFT, Some(MetaAction::Key(0x01)), Some((215, 201)))).is_err(),
            "not a key"
        );
        assert!(
            plan_region(&data, 4, 0, dual(RSHIFT, mute, Some((100, 90)))).is_err(),
            "not one of GG's steps"
        );
        assert!(
            plan_region(&data, 4, 0, dual(0x3A, mute, Some((215, 201)))).is_err(),
            "F1 has no analog switch"
        );
        assert!(
            plan_region(&data, 4, 0, dual(0xE3, mute, Some((215, 201)))).is_err(),
            "LWin"
        );
    }

    /// The very images GG wrote in `C.pcapng`, `D.pcapng` and `E.pcapng` (RShift dual binding), extracted to
    /// `OPENGG_GG_IMAGES`: each step from the one before must give GG's image.
    #[test]
    #[ignore = "requires OPENGG_GG_IMAGES pointing to the images extracted from the dual binding captures"]
    fn real_dual_binding_matches_gg_capture() {
        let dir = std::path::PathBuf::from(std::env::var("OPENGG_GG_IMAGES").unwrap());
        let load = |name: &str| std::fs::read(dir.join(name)).unwrap();
        let before = load("dual-before.bin");
        let set = plan_region(
            &before,
            4,
            0,
            dual(RSHIFT, Some(MetaAction::Media(0xE2)), Some((215, 201))),
        )
        .unwrap();
        assert_eq!(set.image(), &load("dual-mute-4.0.bin")[..]);
        let cleared = plan_region(set.image(), 4, 0, dual(RSHIFT, Some(MetaAction::Clear), None)).unwrap();
        assert_eq!(cleared.image(), &load("dual-cleared.bin")[..]);
        let moved = plan_region(cleared.image(), 4, 0, dual(RSHIFT, None, Some((55, 50)))).unwrap();
        assert_eq!(moved.image(), &load("dual-point-2.0.bin")[..]);

        // `0.pcapng` / `1.pcapng`: from the config GG read at start (13 windows; the rest of the region is what GG
        // wrote back unchanged), Dual actuation 4.0 mm on every key, then Mute on A.
        let all_second = load("d1-second-4.0-all.bin");
        let mut base = load("d0-base-read.bin");
        base.extend_from_slice(&all_second[base.len()..]);
        let every = |point| CanaryChange::Keys {
            release: Vec::new(),
            base: Vec::new(),
            meta: Vec::new(),
            actuation: Vec::new(),
            dual: (0..=u8::MAX)
                .filter(|hid| ANSI.in_all_second(*hid))
                .map(|hid| DualSet {
                    hid,
                    action: None,
                    point: Some(point),
                })
                .collect(),
        };
        let second = plan_region(&base, 4, 0, every((215, 201))).unwrap();
        assert_eq!(second.duals().len(), 61);
        assert_eq!(second.image(), &all_second[..]);
        let mute_a = plan_region(second.image(), 4, 0, dual(0x04, Some(MetaAction::Media(0xE2)), None)).unwrap();
        assert_eq!(mute_a.image(), &load("d1-mute-a.bin")[..]);
        // `2.pcapng`: every key's second point to 2.0 mm.
        let shallower = plan_region(mute_a.image(), 4, 0, every((55, 50))).unwrap();
        assert_eq!(shallower.image(), &load("d2-point-2.0.bin")[..]);
        // `3.pcapng`: A from Mute to B.
        let to_b = plan_region(shallower.image(), 4, 0, dual(0x04, Some(MetaAction::Key(0x05)), None)).unwrap();
        assert_eq!(to_b.image(), &load("d3-key-b.bin")[..]);
        // `4.pcapng`: B removed; `5.pcapng`: Mute again; `6.pcapng`: Mute removed, then every second point off.
        let removed = plan_region(to_b.image(), 4, 0, dual(0x04, Some(MetaAction::Clear), None)).unwrap();
        assert_eq!(removed.image(), &load("d4.bin")[..]);
        let again = plan_region(removed.image(), 4, 0, dual(0x04, Some(MetaAction::Media(0xE2)), None)).unwrap();
        assert_eq!(again.image(), &load("d5.bin")[..]);
        let cleared = plan_region(again.image(), 4, 0, dual(0x04, Some(MetaAction::Clear), None)).unwrap();
        assert_eq!(cleared.image(), &load("d6-save1.bin")[..]);
        let off = plan_region(cleared.image(), 4, 0, every((255, 255))).unwrap();
        assert_eq!(off.image(), &load("d6-save2.bin")[..]);
    }

    /// On the real Config 1 of the 2026-11-20 backup, META + RShift -> Play/Pause and its removal must give the
    /// very images GG wrote in `metabindingset.pcapng` and `metabindingreset.pcapng`.
    #[test]
    #[ignore = "requires OPENGG_OFFLINE_BACKUP pointing to the five-slot 2026-11-20 backup"]
    fn real_backup_meta_matches_gg_capture() {
        let directory = std::env::var_os("OPENGG_OFFLINE_BACKUP").expect("OPENGG_OFFLINE_BACKUP");
        let config1 = std::fs::read(Path::new(&directory).join("slot0.bin")).unwrap();
        let meta = |action| CanaryChange::Keys {
            release: Vec::new(),
            dual: Vec::new(),
            base: Vec::new(),
            meta: vec![MetaRemap { from: RSHIFT, action }],
            actuation: Vec::new(),
        };
        let set = plan_region(&config1, 0, 4, meta(MetaAction::Media(0xCD))).unwrap();
        assert!(
            sha256_hex(set.image()).starts_with("c050419f2ae2962c"),
            "{}",
            sha256_hex(set.image())
        );
        let reset = plan_region(set.image(), 0, 4, meta(MetaAction::Clear)).unwrap();
        // `A.pcapng`: GG wrote A at 3.0 mm (030904a7…), then back at 1.8 mm, the image it started from.
        let a = |actuation, reset| CanaryChange::Keys {
            release: Vec::new(),
            dual: Vec::new(),
            base: Vec::new(),
            meta: Vec::new(),
            actuation: vec![ActuationSet {
                hid: 0x04,
                actuation,
                reset,
            }],
        };
        let deep = plan_region(reset.image(), 0, 4, a(128, 118)).unwrap();
        assert!(
            sha256_hex(deep.image()).starts_with("030904a76bde42d0"),
            "{}",
            sha256_hex(deep.image())
        );
        let back = plan_region(deep.image(), 0, 4, a(46, 42)).unwrap();
        assert_eq!(back.image(), reset.image());
        // `attuazione.pcapng`: every key at 0.1 mm (fbe76643…) and at 0.2 mm (1b3493df…), GG's own set of keys.
        let every = |actuation, reset| CanaryChange::Keys {
            release: Vec::new(),
            dual: Vec::new(),
            base: Vec::new(),
            meta: Vec::new(),
            actuation: (0..=u8::MAX)
                .filter(|hid| {
                    BoardLayout {
                        layout_id: 1,
                        region_id: 3,
                    }
                    .in_all(*hid)
                })
                .map(|hid| ActuationSet { hid, actuation, reset })
                .collect(),
        };
        let shallow = plan_region(reset.image(), 0, 4, every(5, 5)).unwrap();
        assert!(
            sha256_hex(shallow.image()).starts_with("fbe766435c14"),
            "{}",
            sha256_hex(shallow.image())
        );
        let next = plan_region(reset.image(), 0, 4, every(5, 4)).unwrap();
        assert!(
            sha256_hex(next.image()).starts_with("1b3493df1c61"),
            "{}",
            sha256_hex(next.image())
        );
        assert!(
            sha256_hex(reset.image()).starts_with("c15c92b6d5242c87"),
            "{}",
            sha256_hex(reset.image())
        );
    }

    #[test]
    fn journal_round_trips() {
        let temp = tempfile::tempdir().unwrap();
        let data = region();
        let plan = plan_region(&data, 4, 0, CanaryChange::Identity).unwrap();
        let record = CanaryRecord::new(&plan, CANARY_FIRMWARE, &data);
        let journal = Journal::create(temp.path(), &plan, &record).unwrap();
        assert_eq!(Journal::open(journal.dir()).load().unwrap(), record);
        assert_eq!(std::fs::read(journal.dir().join("image.bin")).unwrap(), data);
        let second = Journal::create(temp.path(), &plan, &record).unwrap();
        assert_ne!(second.dir(), journal.dir(), "a directory is never reused");
    }

    /// The canary built on the real 2026-11-20 backup must send GG's own bytes: for every slot, the
    /// RShift → Print Screen image and its 122 frames hash to what GG's capture carried.
    #[test]
    #[ignore = "requires OPENGG_OFFLINE_BACKUP pointing to the five-slot 2026-11-20 backup"]
    fn real_backup_canary_matches_gg_capture() {
        let directory = std::env::var_os("OPENGG_OFFLINE_BACKUP").expect("OPENGG_OFFLINE_BACKUP");
        let backup = crate::devices::keyboards::backup::load_backup(Path::new(&directory)).unwrap();
        let expected = [
            "7fae5c370daa263088fc945efe981ce58b32d67834dcc687347895645fc6956b",
            "87558bdc40e6cbc957642f9f33620d1ebb7d57c0b2259dba83f04adb44ebaddb",
            "20ded60bcb783e2877f65e408b37b4169e772d1df326fcb8c88d288c58e75421",
            "af8f953f086751f6c93610a7f22e4a620c536354612a1f5bbbe1d4c529c12583",
            "8e86a202a2d48d712452e0062dbb02daaa9827120430222843950630ce0dbef2",
        ];
        let captured_frames = [
            "d95dab3b18071dfacf8ac88e310993e8a38a074d11084f8ed3cd02563bc399f5",
            "33915a9e65cf2bb214ad02dad0f2bc862baf4476122e8044cd464a0a8abb0d56",
            "6c6a3f1ac5fead73ee9fad4d9a8c6c4a5fc163da1a40ea14a0ae161b03a536cb",
            "ab1f4fe2e4ba5145f7308d40087ee5ab5c18bab0130bbeed081792339f11e7ec",
            "2beea39d274a3b060826d75a62749e5ba9aa48974fa706a1a98133f51cd9cdb9",
        ];
        for slot in 0..5u8 {
            let data = backup.slot(slot).unwrap();
            let active = if slot == 0 { 1 } else { 0 };
            let plan = plan_region(
                data,
                slot,
                active,
                CanaryChange::Remap {
                    from: RSHIFT,
                    to: PRINT_SCREEN,
                },
            )
            .unwrap();
            assert_eq!(
                sha256_hex(plan.image()),
                expected[slot as usize],
                "image of slot {slot}"
            );
            let mut wire = Vec::new();
            for frame in &plan.write_plan().unwrap().frames {
                let mut report = vec![0; frame.wire_len() + 1];
                frame.serialize(&mut report).unwrap();
                wire.extend_from_slice(&report[1..]);
            }
            assert_eq!(
                sha256_hex(&wire),
                captured_frames[slot as usize],
                "frames of slot {slot}"
            );
        }
    }
}
