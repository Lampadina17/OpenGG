//! Tables of the on-board profile editor.
//!
//! They were ported from the browser editor this replaced (the browser editor this replaced),
//! so the native editor shows the same board and the same names the web one
//! did. The file was generated then; it is plain data now and is edited by hand.
//!
//! The usage-code tables of the legacy platform live in the crate already:
//! `protocol::macho::profile::OFFSET_TO_HID`, `protocol::macho::profile::hid_to_offset` and
//! `protocol::macho::profile::function_name` are the Rust side of the same tables.

/// One row of the board drawing.
pub struct KeyRow {
    /// Y of the row, in units.
    pub y: f32,
    /// The caps of the row, in order.
    pub keys: &'static [KeySpec],
}

/// One cap of the board drawing.
pub struct KeySpec {
    /// HID usage code of the cap.
    pub hid: u8,
    /// Width of the cap, in units.
    pub width: f32,
    /// Height of the cap, in units.
    pub height: f32,
    /// Space before the cap, in units.
    pub gap: f32,
}

/// The rows of the board, top to bottom.
pub const LAYOUT_ROWS: &[KeyRow] = &[
    KeyRow {
        y: 0.0,
        keys: &[
            KeySpec {
                hid: 41,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 58,
                width: 1.0,
                height: 1.0,
                gap: 1.0,
            },
            KeySpec {
                hid: 59,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 60,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 61,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 62,
                width: 1.0,
                height: 1.0,
                gap: 0.5,
            },
            KeySpec {
                hid: 63,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 64,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 65,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 66,
                width: 1.0,
                height: 1.0,
                gap: 0.5,
            },
            KeySpec {
                hid: 67,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 68,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 69,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 70,
                width: 1.0,
                height: 1.0,
                gap: 1.0,
            },
            KeySpec {
                hid: 71,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 72,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
        ],
    },
    KeyRow {
        y: 1.3,
        keys: &[
            KeySpec {
                hid: 53,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 30,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 31,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 32,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 33,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 34,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 35,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 36,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 37,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 38,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 39,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 45,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 46,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 42,
                width: 2.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 73,
                width: 1.0,
                height: 1.0,
                gap: 1.0,
            },
            KeySpec {
                hid: 74,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 75,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 83,
                width: 1.0,
                height: 1.0,
                gap: 1.0,
            },
            KeySpec {
                hid: 84,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 85,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 86,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
        ],
    },
    KeyRow {
        y: 2.3,
        keys: &[
            KeySpec {
                hid: 43,
                width: 1.5,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 20,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 26,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 8,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 21,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 23,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 28,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 24,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 12,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 18,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 19,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 47,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 48,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 49,
                width: 1.5,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 76,
                width: 1.0,
                height: 1.0,
                gap: 1.0,
            },
            KeySpec {
                hid: 77,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 78,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 95,
                width: 1.0,
                height: 1.0,
                gap: 1.0,
            },
            KeySpec {
                hid: 96,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 97,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 87,
                width: 1.0,
                height: 2.0,
                gap: 0.0,
            },
        ],
    },
    KeyRow {
        y: 3.3,
        keys: &[
            KeySpec {
                hid: 57,
                width: 1.75,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 4,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 22,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 7,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 9,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 10,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 11,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 13,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 14,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 15,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 51,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 52,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 40,
                width: 2.25,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 92,
                width: 1.0,
                height: 1.0,
                gap: 5.0,
            },
            KeySpec {
                hid: 93,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 94,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
        ],
    },
    KeyRow {
        y: 4.3,
        keys: &[
            KeySpec {
                hid: 225,
                width: 2.25,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 29,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 27,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 6,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 5,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 25,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 17,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 16,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 54,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 55,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 56,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 229,
                width: 2.75,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 82,
                width: 1.0,
                height: 1.0,
                gap: 2.0,
            },
            KeySpec {
                hid: 89,
                width: 1.0,
                height: 1.0,
                gap: 2.0,
            },
            KeySpec {
                hid: 90,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 91,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 88,
                width: 1.0,
                height: 2.0,
                gap: 0.0,
            },
        ],
    },
    KeyRow {
        y: 5.3,
        keys: &[
            KeySpec {
                hid: 224,
                width: 1.25,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 227,
                width: 1.25,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 226,
                width: 1.25,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 44,
                width: 6.25,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 230,
                width: 1.25,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 231,
                width: 1.25,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 101,
                width: 1.25,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 228,
                width: 1.25,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 80,
                width: 1.0,
                height: 1.0,
                gap: 1.0,
            },
            KeySpec {
                hid: 81,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 79,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
            KeySpec {
                hid: 98,
                width: 2.0,
                height: 1.0,
                gap: 1.0,
            },
            KeySpec {
                hid: 99,
                width: 1.0,
                height: 1.0,
                gap: 0.0,
            },
        ],
    },
];

/// Names for the HID keyboard page usages. An unlisted code is shown as hex.
///
/// The wheel keys above the numpad carry GG's own codes, past the byte range.
pub const KEY_NAMES: &[(u16, &str)] = &[
    (0x0004u16, "A"),
    (0x0005u16, "B"),
    (0x0006u16, "C"),
    (0x0007u16, "D"),
    (0x0008u16, "E"),
    (0x0009u16, "F"),
    (0x000au16, "G"),
    (0x000bu16, "H"),
    (0x000cu16, "I"),
    (0x000du16, "J"),
    (0x000eu16, "K"),
    (0x000fu16, "L"),
    (0x0010u16, "M"),
    (0x0011u16, "N"),
    (0x0012u16, "O"),
    (0x0013u16, "P"),
    (0x0014u16, "Q"),
    (0x0015u16, "R"),
    (0x0016u16, "S"),
    (0x0017u16, "T"),
    (0x0018u16, "U"),
    (0x0019u16, "V"),
    (0x001au16, "W"),
    (0x001bu16, "X"),
    (0x001cu16, "Y"),
    (0x001du16, "Z"),
    (0x001eu16, "1"),
    (0x001fu16, "2"),
    (0x0020u16, "3"),
    (0x0021u16, "4"),
    (0x0022u16, "5"),
    (0x0023u16, "6"),
    (0x0024u16, "7"),
    (0x0025u16, "8"),
    (0x0026u16, "9"),
    (0x0027u16, "0"),
    (0x0028u16, "Enter"),
    (0x0029u16, "Esc"),
    (0x002au16, "Bksp"),
    (0x002bu16, "Tab"),
    (0x002cu16, "Space"),
    (0x002du16, "-"),
    (0x002eu16, "="),
    (0x002fu16, "["),
    (0x0030u16, "]"),
    (0x0031u16, "\\"),
    (0x0032u16, "NONUS"),
    (0x0033u16, ";"),
    (0x0034u16, "'"),
    (0x0035u16, "`"),
    (0x0036u16, ","),
    (0x0037u16, "."),
    (0x0038u16, "/"),
    (0x0039u16, "Caps"),
    (0x003au16, "F1"),
    (0x003bu16, "F2"),
    (0x003cu16, "F3"),
    (0x003du16, "F4"),
    (0x003eu16, "F5"),
    (0x003fu16, "F6"),
    (0x0040u16, "F7"),
    (0x0041u16, "F8"),
    (0x0042u16, "F9"),
    (0x0043u16, "F10"),
    (0x0044u16, "F11"),
    (0x0045u16, "F12"),
    (0x0046u16, "PrtSc"),
    (0x0047u16, "ScrLk"),
    (0x0048u16, "Pause"),
    (0x0049u16, "Ins"),
    (0x004au16, "Home"),
    (0x004bu16, "PgUp"),
    (0x004cu16, "Del"),
    (0x004du16, "End"),
    (0x004eu16, "PgDn"),
    (0x004fu16, "Right"),
    (0x0050u16, "Left"),
    (0x0051u16, "Down"),
    (0x0052u16, "Up"),
    (0x0053u16, "NumLk"),
    (0x0054u16, "Ke /"),
    (0x0055u16, "Ke *"),
    (0x0056u16, "Ke -"),
    (0x0057u16, "Ke +"),
    (0x0058u16, "Ke Ent"),
    (0x0059u16, "Ke 1"),
    (0x005au16, "Ke 2"),
    (0x005bu16, "Ke 3"),
    (0x005cu16, "Ke 4"),
    (0x005du16, "Ke 5"),
    (0x005eu16, "Ke 6"),
    (0x005fu16, "Ke 7"),
    (0x0060u16, "Ke 8"),
    (0x0061u16, "Ke 9"),
    (0x0062u16, "Ke 0"),
    (0x0063u16, "Ke ."),
    (0x0064u16, "Ke ,"),
    (0x0065u16, "Menu"),
    (0x0085u16, "Int1"),
    (0x0086u16, "Int2"),
    (0x0087u16, "Int3"),
    (0x0088u16, "Int4"),
    (0x0089u16, "Int5"),
    (0x008au16, "Int6"),
    (0x008bu16, "Int7"),
    (0x00e0u16, "LCtrl"),
    (0x00e1u16, "LShft"),
    (0x00e2u16, "LAlt"),
    (0x00e3u16, "LWin"),
    (0x00e4u16, "RCtrl"),
    (0x00e5u16, "RShft"),
    (0x00e6u16, "RAlt"),
    (0x00e7u16, "RWin"),
    (0x00f0u16, "Fn F0"),
    (0x00f1u16, "Fn F1"),
    (0x00f2u16, "Fn F2"),
    (0x00f3u16, "Fn F3"),
    (0x00f4u16, "Fn F4"),
    (0x00f5u16, "Fn F5"),
    (0x00f6u16, "Fn F6"),
    (0x00f7u16, "Fn F7"),
    (0x00f8u16, "Fn F8"),
    (0x0100u16, "Wheel ↑"),
    (0x0101u16, "Wheel ↓"),
];

/// Names for the consumer page usages GG's own media cluster uses.
///
/// The same numbers are keyboard-page usages under other functions (0xe2 is
/// LAlt for a keyboard combo), so the name follows the mapping's function byte:
/// only `media_key` (0x61) reads its codes out of this table.
pub const MEDIA_NAMES: &[(u8, &str)] = &[
    (0xb5, "Next track"),
    (0xb6, "Previous track"),
    (0xcd, "Play/Pause"),
    (0xe2, "Mute"),
    (0xe9, "Volume up"),
    (0xea, "Volume down"),
];

/// The board legends of the numpad, which is drawn as its own block.
pub const LAYOUT_LABELS: &[(u8, &str)] = &[
    (0x53, "NumLk"),
    (0x54, "/"),
    (0x55, "*"),
    (0x56, "-"),
    (0x57, "+"),
    (0x58, "Enter"),
    (0x59, "1"),
    (0x5a, "2"),
    (0x5b, "3"),
    (0x5c, "4"),
    (0x5d, "5"),
    (0x5e, "6"),
    (0x5f, "7"),
    (0x60, "8"),
    (0x61, "9"),
    (0x62, "0"),
    (0x63, "."),
    (0x64, ","),
];

/// The short word the Meta cap prints for an action.
pub const META_CAP_LABELS: &[(u8, &str)] = &[
    (0x01, "Profile"),
    (0x02, "Macro"),
    (0x03, "Bright down"),
    (0x04, "Bright up"),
    (0x05, "Lock Win"),
    (0x06, "Act down"),
    (0x07, "Act up"),
    (0x08, "Rapid Trg"),
    (0x0a, "Rapid Tap"),
];

/// The name of a HID keyboard page usage, if it has one.
pub fn key_name(hid: u8) -> Option<&'static str> {
    KEY_NAMES
        .iter()
        .find(|(code, _)| *code == u16::from(hid))
        .map(|(_, name)| *name)
}

/// The keys a binding can name, as (usage code, name) pairs.
///
/// GG's own function codes (`0xF0` and up) are left out: they are not keys.
pub fn named_keys() -> Vec<(u8, &'static str)> {
    KEY_NAMES
        .iter()
        .filter(|(code, _)| *code <= 0x00e7)
        .map(|(code, name)| (*code as u8, *name))
        .collect()
}

/// The name of a consumer page usage, if it has one.
pub fn media_name(code: u8) -> Option<&'static str> {
    MEDIA_NAMES.iter().find(|(c, _)| *c == code).map(|(_, name)| *name)
}

/// The board legend of a cap.
pub fn board_label(hid: u8) -> String {
    // The META key of the 2022+ family: GG gives it its own code, not a usage code.
    if hid == 0xF0 {
        return "META".to_string();
    }
    if let Some((_, name)) = LAYOUT_LABELS.iter().find(|(code, _)| *code == hid) {
        return (*name).to_string();
    }
    key_name(hid)
        .map(str::to_string)
        .unwrap_or_else(|| format!("0x{hid:02x}"))
}
