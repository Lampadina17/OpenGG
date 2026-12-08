//! The characters a text macro types, and the keys they need.
//!
//! GG's "Text Macro" pastes a script into the game: the characters are typed one after the other,
//! each held for a while and separated by a pause. This module is the mapping from a character to
//! the keystrokes that type it, on a US layout - the layout GG's own window offers.
//!
//! A character that the layout cannot type is refused rather than approximated: a text macro that
//! types something else than what was asked for is worse than one that is not offered at all.

use super::keys::InputKey;

/// The keystrokes one character needs.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Character {
    /// The key that types the character.
    pub key: InputKey,
    /// Whether shift is held while the key is down.
    pub shift: bool,
}

/// The letter of the alphabet and the key that types it.
const LETTERS: [(char, u16); 26] = [
    ('a', 30),
    ('b', 48),
    ('c', 46),
    ('d', 32),
    ('e', 18),
    ('f', 33),
    ('g', 34),
    ('h', 35),
    ('i', 23),
    ('j', 36),
    ('k', 37),
    ('l', 38),
    ('m', 50),
    ('n', 49),
    ('o', 24),
    ('p', 25),
    ('q', 16),
    ('r', 19),
    ('s', 31),
    ('t', 20),
    ('u', 22),
    ('v', 47),
    ('w', 17),
    ('x', 45),
    ('y', 21),
    ('z', 44),
];

/// The digit and the symbol the shifted key carries.
const DIGITS: [(char, char, u16); 10] = [
    ('1', '!', 2),
    ('2', '@', 3),
    ('3', '#', 4),
    ('4', '$', 5),
    ('5', '%', 6),
    ('6', '^', 7),
    ('7', '&', 8),
    ('8', '*', 9),
    ('9', '(', 10),
    ('0', ')', 11),
];

/// The character of the punctuation row of a US layout, the symbol the shifted key carries and the
/// key that types them.
const PUNCTUATION: [(char, char, u16); 10] = [
    ('-', '_', 12),
    ('=', '+', 13),
    ('[', '{', 26),
    (']', '}', 27),
    ('\\', '|', 43),
    (';', ':', 39),
    ('\'', '"', 40),
    (',', '<', 51),
    ('.', '>', 52),
    ('/', '?', 53),
];

/// The key of the space, the newline and the tab.
const SPACE: u16 = 57;
const ENTER: u16 = 28;
const TAB: u16 = 15;
/// The key of the backquote, whose shifted form is the tilde.
const GRAVE: u16 = 41;

/// The keystrokes a character needs, or `None` when the layout cannot type it.
#[must_use]
pub fn character_of(character: char) -> Option<Character> {
    let plain = match character {
        ' ' => Some((SPACE, false)),
        '\n' => Some((ENTER, false)),
        '\t' => Some((TAB, false)),
        '~' => Some((GRAVE, true)),
        other => {
            if let Some((_, code)) = LETTERS.iter().find(|(letter, _)| *letter == other) {
                Some((*code, false))
            } else if let Some((_, code)) = LETTERS.iter().find(|(letter, _)| letter.to_ascii_uppercase() == other) {
                Some((*code, true))
            } else if let Some((_, _, code)) = DIGITS.iter().find(|(digit, _, _)| *digit == other) {
                Some((*code, false))
            } else if let Some((_, _, code)) = DIGITS.iter().find(|(_, shifted, _)| *shifted == other) {
                Some((*code, true))
            } else if let Some((_, _, code)) = PUNCTUATION.iter().find(|(plain, _, _)| *plain == other) {
                Some((*code, false))
            } else if let Some((_, _, code)) = PUNCTUATION.iter().find(|(_, shifted, _)| *shifted == other) {
                Some((*code, true))
            } else {
                None
            }
        }
    };
    plain.map(|(code, shift)| Character {
        key: InputKey::from_code(code),
        shift,
    })
}

/// The characters of a text that the layout can type, and the ones it cannot.
///
/// The characters are the ones of a text that the layout can type, in order.
#[must_use]
pub fn characters_of(text: &str) -> (Vec<Character>, Vec<char>) {
    let mut typed = Vec::new();
    let mut refused = Vec::new();
    for character in text.chars() {
        match character_of(character) {
            Some(character) => typed.push(character),
            None => refused.push(character),
        }
    }
    (typed, refused)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_letters_type_themselves() {
        for (letter, code) in LETTERS {
            let character = character_of(letter).expect("the letter");
            assert_eq!(character.key, InputKey::from_code(code));
            assert!(!character.shift);
            let upper = character_of(letter.to_ascii_uppercase()).expect("the upper letter");
            assert_eq!(upper.key, InputKey::from_code(code));
            assert!(upper.shift);
        }
    }

    #[test]
    fn the_digits_carry_their_symbols() {
        for (digit, symbol, code) in DIGITS {
            let plain = character_of(digit).expect("the digit");
            assert_eq!(plain.key, InputKey::from_code(code));
            assert!(!plain.shift);
            let shifted = character_of(symbol).expect("the symbol");
            assert_eq!(shifted.key, InputKey::from_code(code));
            assert!(shifted.shift);
        }
    }

    #[test]
    fn the_punctuation_carries_its_shifted_forms() {
        for (plain, shifted, code) in PUNCTUATION {
            let low = character_of(plain).expect("the character");
            assert_eq!(low.key, InputKey::from_code(code));
            assert!(!low.shift);
            let high = character_of(shifted).expect("the shifted character");
            assert_eq!(high.key, InputKey::from_code(code));
            assert!(high.shift);
        }
    }

    #[test]
    fn the_space_the_newline_and_the_tab_type() {
        assert_eq!(character_of(' ').expect("the space").key, InputKey::from_code(SPACE));
        assert_eq!(character_of('\n').expect("the newline").key, InputKey::from_code(ENTER));
        assert_eq!(character_of('\t').expect("the tab").key, InputKey::from_code(TAB));
        assert_eq!(character_of('~').expect("the tilde").key, InputKey::from_code(GRAVE));
    }

    #[test]
    fn a_character_the_layout_cannot_type_is_refused() {
        assert!(character_of('€').is_none());
        assert!(character_of('あ').is_none());
        let (typed, refused) = characters_of("ciao €");
        assert_eq!(typed.len(), 5, "the four letters and the space");
        assert_eq!(refused, vec!['€']);
    }
}
