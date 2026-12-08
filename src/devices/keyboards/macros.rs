//! The macros of a keyboard: the records of the macro block and how they are composed.
//!
//! A macro is a record of the 9,600-byte macro block of the on-board profile: an eight-byte header
//! and a list of events of four bytes each. The keyboard plays the events when the key bound to the
//! record is pressed.
//!
//! The grammar is GG's own. It was read out of two places that agree on every byte:
//!
//! - the block a keyboard wrote (`Some rebounds`, an Apex 7 with GG macros): five records of 28,
//!   28, 28, 16 and 12 bytes, then the zero pad;
//! - the engine that converts the macros of a profile
//!   (`pkg/models/macro/convert.libsteelTranslateMacroToOnboard` of the GG bundle).
//!
//! ```text
//! header   0x77 | playback u8 | events u16 LE | flags u16 LE | delay u16 LE    (8 bytes)
//! key      0x02 | key u8 | 0x01 | direction                                    (4 bytes)
//! wait     0x04 | 0x00 | ms u16 LE                                           (4 bytes)
//! ```
//!
//! The word behind the playback type is the number of the events of the record, the two bytes
//! behind it are the flags GG writes (`01 01`) and the last word is the delay between two plays,
//! in milliseconds (GG's own default is 15).
//!
//! A key bound to a macro names its record by the **offset of the record in the block, in four-byte
//! units**: the first record is at 0, the second at 7 when the first one holds five events. The byte
//! the binding carries holds 255, so the first 255 units (1,020 bytes) of the block can be named.

use crate::error::{Error, Result};

use super::protocol::macho::profile::MACRO_DATA_LEN;

/// The marker that starts a record of the block.
pub const MACRO_RECORD_MARKER: u8 = 0x77;

/// The bytes of the header of a record.
pub const MACRO_HEADER_LEN: usize = 8;

/// The bytes of one event.
pub const MACRO_EVENT_LEN: usize = 4;

/// The units of the block a header takes: eight bytes are two units of four bytes.
pub const MACRO_HEADER_UNITS: u16 = 2;

/// The playback type of a record that plays its events once.
pub const MACRO_PLAYBACK_ONCE: u8 = 1;

/// The playback type of a record that plays its events a number of times.
pub const MACRO_PLAYBACK_REPEAT: u8 = 2;

/// The playback type of a record that plays while the key is held.
pub const MACRO_PLAYBACK_REPEAT_WHILE_PRESSED: u8 = 3;

/// The playback type of a record that toggles itself on every press.
pub const MACRO_PLAYBACK_TOGGLE: u8 = 4;

/// The playback type of a record that holds while the key is held.
pub const MACRO_PLAYBACK_TOGGLE_HOLD: u8 = 5;

/// The playback types GG knows.
pub const MACRO_PLAYBACKS: [u8; 5] = [
    MACRO_PLAYBACK_ONCE,
    MACRO_PLAYBACK_REPEAT,
    MACRO_PLAYBACK_REPEAT_WHILE_PRESSED,
    MACRO_PLAYBACK_TOGGLE,
    MACRO_PLAYBACK_TOGGLE_HOLD,
];

/// The opcode of a key event.
pub const MACRO_EVENT_KEY: u8 = 0x02;

/// The opcode of a wait.
pub const MACRO_EVENT_WAIT: u8 = 0x04;

/// The flags GG writes behind the number of the events.
pub const MACRO_FLAGS: u16 = 0x0101;

/// The delay GG writes between two plays, in milliseconds.
pub const MACRO_DELAY_MS: u16 = 15;

/// One event of a macro.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MacroEvent {
    /// A key of the keyboard: its HID code, pressed or released.
    Key {
        /// The HID code of the key.
        key: u8,
        /// Whether the key goes down (`true`) or comes up (`false`).
        down: bool,
    },
    /// A pause, in milliseconds.
    Wait {
        /// The length of the pause.
        ms: u16,
    },
    /// An event the editor does not compose: a mouse button, the wheel, the tilt. The four bytes
    /// are kept as they are, so a block read from a keyboard goes back unchanged.
    Other {
        /// The four bytes of the event.
        bytes: [u8; 4],
    },
}

impl MacroEvent {
    /// The four bytes of the event.
    #[must_use]
    pub fn to_bytes(self) -> [u8; 4] {
        match self {
            MacroEvent::Key { key, down } => [MACRO_EVENT_KEY, key, 0x01, u8::from(down)],
            MacroEvent::Wait { ms } => [MACRO_EVENT_WAIT, 0x00, (ms & 0xff) as u8, (ms >> 8) as u8],
            MacroEvent::Other { bytes } => bytes,
        }
    }

    /// The event of four bytes, when they are one the editor knows.
    #[must_use]
    pub fn from_bytes(bytes: [u8; 4]) -> MacroEvent {
        match bytes[0] {
            MACRO_EVENT_KEY => MacroEvent::Key {
                key: bytes[1],
                down: bytes[3] != 0,
            },
            MACRO_EVENT_WAIT => MacroEvent::Wait {
                ms: u16::from_le_bytes([bytes[2], bytes[3]]),
            },
            _ => MacroEvent::Other { bytes },
        }
    }
}

/// One record of the macro block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MacroRecord {
    /// The playback type, one of the [`MACRO_PLAYBACKS`].
    pub playback: u8,
    /// The two bytes GG writes behind the number of the events.
    pub flags: u16,
    /// The delay between two plays, in milliseconds.
    pub delay_ms: u16,
    /// The events, in the order the keyboard plays them.
    pub events: Vec<MacroEvent>,
}

impl MacroRecord {
    /// A record that plays its events once.
    #[must_use]
    pub fn once(events: Vec<MacroEvent>) -> Self {
        Self {
            playback: MACRO_PLAYBACK_ONCE,
            flags: MACRO_FLAGS,
            delay_ms: MACRO_DELAY_MS,
            events,
        }
    }

    /// The number of the events of the record: the word behind the playback type.
    #[must_use]
    pub fn event_count(&self) -> u16 {
        u16::try_from(self.events.len()).unwrap_or(u16::MAX)
    }

    /// The units of the block the record takes: its header and its events.
    #[must_use]
    pub fn units(&self) -> u16 {
        MACRO_HEADER_UNITS.saturating_add(self.event_count())
    }

    /// The bytes of the record: the header and its events.
    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(MACRO_HEADER_LEN + self.events.len() * MACRO_EVENT_LEN);
        bytes.push(MACRO_RECORD_MARKER);
        bytes.push(self.playback);
        bytes.extend_from_slice(&self.event_count().to_le_bytes());
        bytes.extend_from_slice(&self.flags.to_le_bytes());
        bytes.extend_from_slice(&self.delay_ms.to_le_bytes());
        for event in &self.events {
            bytes.extend_from_slice(&event.to_bytes());
        }
        bytes
    }

    /// A macro built from a recorded sequence of keystrokes: every key is pressed, held for
    /// `hold_ms`, released, and followed by a pause of `pause_ms`.
    #[must_use]
    pub fn from_keystrokes(strokes: &[Keystroke]) -> Self {
        let mut events = Vec::new();
        for stroke in strokes {
            events.extend(stroke.events());
        }
        Self::once(events)
    }
}

/// One keystroke of a recorded macro: the key, how long it is held and how long the pause after it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Keystroke {
    /// The HID usage code of the key.
    pub key: u8,
    /// How long the key is held, in milliseconds.
    pub hold_ms: u16,
    /// How long the macro waits after the key, in milliseconds.
    pub pause_ms: u16,
}

impl Keystroke {
    /// A keystroke with no pause behind it.
    #[must_use]
    pub const fn new(key: u8, hold_ms: u16) -> Self {
        Self {
            key,
            hold_ms,
            pause_ms: 0,
        }
    }

    /// The events of the keystroke: the key goes down, the macro waits, the key comes up, and the
    /// macro waits again when the stroke carries a pause.
    #[must_use]
    pub fn events(&self) -> Vec<MacroEvent> {
        let mut events = vec![
            MacroEvent::Key {
                key: self.key,
                down: true,
            },
            MacroEvent::Wait { ms: self.hold_ms },
            MacroEvent::Key {
                key: self.key,
                down: false,
            },
        ];
        if self.pause_ms > 0 {
            events.push(MacroEvent::Wait { ms: self.pause_ms });
        }
        events
    }
}

/// A record of the block and where it sits in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedRecord {
    /// The offset of the record in the block, in bytes.
    pub offset: usize,
    /// The record itself.
    pub record: MacroRecord,
}

impl DecodedRecord {
    /// The number a binding carries to name this record: its offset in four-byte units.
    #[must_use]
    pub fn index(&self) -> u16 {
        (self.offset / MACRO_EVENT_LEN) as u16
    }
}

/// The offset of every record of a list, in the units of the block: the number a binding carries.
///
/// The list is packed: the offsets are the ones a write produces.
#[must_use]
pub fn record_offsets(records: &[MacroRecord]) -> Vec<u16> {
    let mut offsets = Vec::with_capacity(records.len());
    let mut at = 0u16;
    for record in records {
        offsets.push(at);
        at = at.saturating_add(record.units());
    }
    offsets
}

/// The record an index names, when the block holds one there.
///
/// The index is the offset of the record in the block, in four-byte units: the record that starts
/// there is the one the key plays. An index that falls inside a record names it too.
#[must_use]
pub fn resolve_index(decoded: &[DecodedRecord], index: u8) -> Option<usize> {
    let wanted = u32::from(index) * u32::try_from(MACRO_EVENT_LEN).unwrap_or(4);
    for (ordinal, entry) in decoded.iter().enumerate() {
        let start = entry.offset as u32;
        let end = start + u32::try_from(entry.record.to_bytes().len()).unwrap_or(0);
        if wanted >= start && wanted < end {
            return Some(ordinal);
        }
    }
    None
}

/// The record an index names, when the list of records is packed.
///
/// The index is the offset of the record in the block, in four-byte units: the record that starts
/// there is the one the key plays. An index that falls inside a record names it too.
#[must_use]
pub fn resolve_packed(records: &[MacroRecord], index: u8) -> Option<usize> {
    let mut at = 0u32;
    for (ordinal, record) in records.iter().enumerate() {
        let end = at + u32::from(record.units());
        if u32::from(index) >= at && u32::from(index) < end {
            return Some(ordinal);
        }
        at = end;
    }
    None
}

/// The index a binding carries to name the record of an ordinal.
pub fn macro_index(records: &[MacroRecord], ordinal: usize) -> Result<u8> {
    let offsets = record_offsets(records);
    let offset = offsets.get(ordinal).copied().ok_or_else(|| {
        Error::Profile(format!(
            "the profile holds {} macros, there is no macro {ordinal}",
            records.len()
        ))
    })?;
    u8::try_from(offset).map_err(|_| {
        Error::Profile(format!(
            "the macro {ordinal} sits at {offset} of the block, past the byte the binding carries"
        ))
    })
}

/// The records of a macro block, and a note when the block stops making sense.
///
/// The walk follows the number of the events of every record, so it lands on the record that
/// follows; a zero byte is a gap between the records and is stepped over.
pub fn decode_block(block: &[u8]) -> (Vec<DecodedRecord>, Option<String>) {
    let mut records: Vec<DecodedRecord> = Vec::new();
    let mut at = 0usize;
    while at < block.len() {
        if block[at] == 0 {
            at += 1;
            continue;
        }
        if block[at] != MACRO_RECORD_MARKER {
            return (
                records,
                Some(format!(
                    "a record at +{at} starts with 0x{:02X}, not the marker 0x77",
                    block[at]
                )),
            );
        }
        if at + MACRO_HEADER_LEN > block.len() {
            return (
                records,
                Some(format!("the header of the record at +{at} runs past the block end")),
            );
        }
        let playback = block[at + 1];
        let count = u16::from_le_bytes([block[at + 2], block[at + 3]]) as usize;
        let flags = u16::from_le_bytes([block[at + 4], block[at + 5]]);
        let delay_ms = u16::from_le_bytes([block[at + 6], block[at + 7]]);
        let mut events = Vec::with_capacity(count);
        let mut pos = at + MACRO_HEADER_LEN;
        let mut broken = None;
        for _ in 0..count {
            if pos + MACRO_EVENT_LEN > block.len() {
                broken = Some(format!(
                    "the events of the record at +{at} run past the block end: {} bytes left, an event needs {MACRO_EVENT_LEN}",
                    block.len() - pos
                ));
                break;
            }
            events.push(MacroEvent::from_bytes([
                block[pos],
                block[pos + 1],
                block[pos + 2],
                block[pos + 3],
            ]));
            pos += MACRO_EVENT_LEN;
        }
        records.push(DecodedRecord {
            offset: at,
            record: MacroRecord {
                playback,
                flags,
                delay_ms,
                events,
            },
        });
        if let Some(reason) = broken {
            return (records, Some(reason));
        }
        at = pos;
    }
    (records, None)
}

/// Pack the records into the macro block of an on-board profile.
///
/// The block is `len` bytes, the records are packed from its start and the rest is zero padding. The
/// order of the records is the order the bindings resolve in: the binding of a key names a record by
/// its offset in the block, so a record that moves changes what the keys bound to it play.
pub fn encode_block(records: &[MacroRecord], len: usize) -> Result<Vec<u8>> {
    let mut block = vec![0u8; len];
    let mut at = 0usize;
    for record in records {
        let bytes = record.to_bytes();
        if at + bytes.len() > len {
            return Err(Error::Profile(format!(
                "the macro records need {} bytes, the block holds {len}",
                at + bytes.len()
            )));
        }
        block[at..at + bytes.len()].copy_from_slice(&bytes);
        at += bytes.len();
    }
    Ok(block)
}

/// Pack the records into the macro block of the on-board profile of a keyboard.
pub fn encode_default_block(records: &[MacroRecord]) -> Result<Vec<u8>> {
    encode_block(records, MACRO_DATA_LEN)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(key: u8) -> MacroEvent {
        MacroEvent::Key { key, down: true }
    }

    fn release(key: u8) -> MacroEvent {
        MacroEvent::Key { key, down: false }
    }

    fn wait(ms: u16) -> MacroEvent {
        MacroEvent::Wait { ms }
    }

    #[test]
    fn a_record_is_the_header_and_its_events() {
        let record = MacroRecord::once(vec![press(4), release(4)]);
        assert_eq!(
            record.to_bytes(),
            vec![
                0x77, 0x01, 0x02, 0x00, 0x01, 0x01, 0x0F, 0x00, 0x02, 0x04, 0x01, 0x01, 0x02, 0x04, 0x01, 0x00,
            ]
        );
    }

    #[test]
    fn the_header_carries_the_number_of_the_events_and_the_delay() {
        let record = MacroRecord {
            playback: MACRO_PLAYBACK_TOGGLE,
            flags: MACRO_FLAGS,
            delay_ms: 20,
            events: vec![press(0x25), press(0x06), wait(20), release(0x06), release(0x25)],
        };
        let bytes = record.to_bytes();
        assert_eq!(bytes[0], 0x77, "the marker");
        assert_eq!(bytes[1], MACRO_PLAYBACK_TOGGLE, "the playback type");
        assert_eq!(u16::from_le_bytes([bytes[2], bytes[3]]), 5, "the number of the events");
        assert_eq!(u16::from_le_bytes([bytes[4], bytes[5]]), MACRO_FLAGS, "the flags");
        assert_eq!(u16::from_le_bytes([bytes[6], bytes[7]]), 20, "the delay");
        // The five events, four bytes each.
        assert_eq!(&bytes[8..12], &[0x02, 0x25, 0x01, 0x01], "the press");
        assert_eq!(&bytes[12..16], &[0x02, 0x06, 0x01, 0x01], "the second press");
        assert_eq!(&bytes[16..20], &[0x04, 0x00, 0x14, 0x00], "the wait");
        assert_eq!(&bytes[20..24], &[0x02, 0x06, 0x01, 0x00], "the release");
        assert_eq!(&bytes[24..28], &[0x02, 0x25, 0x01, 0x00], "the second release");
    }

    #[test]
    fn a_record_decodes_back_into_the_same_events() {
        let record = MacroRecord::once(vec![press(0x1E), release(0x1E), wait(15), press(0x1F)]);
        let block = encode_default_block(std::slice::from_ref(&record)).expect("the block");
        let (records, note) = decode_block(&block);
        assert!(note.is_none(), "{note:?}");
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].record.playback, MACRO_PLAYBACK_ONCE);
        assert_eq!(records[0].record.delay_ms, MACRO_DELAY_MS);
        assert_eq!(records[0].record.events, record.events);
        assert_eq!(records[0].index(), 0, "the first record is at the start of the block");
    }

    #[test]
    fn the_index_of_a_binding_is_the_offset_of_the_record() {
        // The block of a keyboard with GG macros: five records of 28, 28, 28, 16 and 12 bytes.
        let records = vec![
            MacroRecord::once(vec![press(0xE0), press(0x06), wait(20), release(0x06), release(0xE0)]),
            MacroRecord::once(vec![press(0xE0), press(0x19), wait(20), release(0x19), release(0xE0)]),
            MacroRecord::once(vec![press(0xE0), press(0x1B), wait(20), release(0x1B), release(0xE0)]),
            MacroRecord::once(vec![press(0x25), release(0x25)]),
            MacroRecord::once(vec![MacroEvent::Other {
                bytes: [0x00, 0x03, 0x01, 0x01],
            }]),
        ];
        assert_eq!(record_offsets(&records), vec![0, 7, 14, 21, 25]);
        // The bindings of that profile carry 0, 7, 11 and 21.
        let block = encode_default_block(&records).expect("the block");
        let (decoded, note) = decode_block(&block);
        assert!(note.is_none(), "{note:?}");
        assert_eq!(resolve_index(&decoded, 0), Some(0));
        assert_eq!(resolve_index(&decoded, 7), Some(1));
        assert_eq!(
            resolve_index(&decoded, 11),
            Some(1),
            "an index inside the record names it"
        );
        assert_eq!(resolve_index(&decoded, 21), Some(3));
        assert_eq!(resolve_index(&decoded, 200), None);
        assert_eq!(macro_index(&records, 3).expect("the index"), 21);
    }

    #[test]
    fn a_keystroke_is_a_press_a_wait_and_a_release() {
        let stroke = Keystroke {
            key: 4,
            hold_ms: 30,
            pause_ms: 5,
        };
        assert_eq!(stroke.events(), vec![press(4), wait(30), release(4), wait(5)]);
    }
}
