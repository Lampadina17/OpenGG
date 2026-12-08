//! Validated key bindings.
//!
//! The actions are the ones GG's own window offers: a key, a combination of keys, a text to type and a
//! command to run. The last two are what GG's engine does on Windows; here the remapper does them
//! itself, which is the point of the software path.
//!
//! A binding is validated when it is built: a text that the layout cannot type, an empty command or a
//! combination that repeats a key are refused there and never reach the keyboard.

use std::collections::HashMap;
use std::time::Duration;

use super::keys::InputKey;
use super::remapper::ScriptStep;
use super::text::{Character, characters_of};
use crate::error::{Error, Result};

/// Longest chord a single key may emit.
pub const MAX_COMBO_LEN: usize = 4;

/// How long a character of a text macro is held, in milliseconds.
pub const DEFAULT_TEXT_HOLD_MS: u16 = 20;

/// How long the remapper waits between two characters of a text macro, in milliseconds.
pub const DEFAULT_TEXT_PAUSE_MS: u16 = 20;

/// The longest a text macro may be, in characters.
pub const MAX_TEXT_LEN: usize = 512;

/// A text to type, and how the remapper types it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TextAction {
    /// The characters, in the order they are typed.
    pub characters: Vec<Character>,
    /// How long a character is held.
    pub hold: Duration,
    /// How long the remapper waits after a character, before the next one.
    pub pause: Duration,
}

impl TextAction {
    /// The action that types a text.
    ///
    /// # Errors
    ///
    /// Returns an error when the text is empty, longer than [`MAX_TEXT_LEN`], or holds a character the
    /// layout cannot type.
    pub fn new(text: &str, hold: Duration, pause: Duration) -> Result<Self> {
        if text.is_empty() {
            return Err(Error::InvalidConfig("a text macro needs a text".to_string()));
        }
        if text.chars().count() > MAX_TEXT_LEN {
            return Err(Error::InvalidConfig(format!(
                "a text macro holds at most {MAX_TEXT_LEN} characters"
            )));
        }
        let (characters, refused) = characters_of(text);
        if !refused.is_empty() {
            return Err(Error::InvalidConfig(format!(
                "the layout cannot type {}",
                refused.iter().collect::<String>()
            )));
        }
        Ok(Self {
            characters,
            hold,
            pause,
        })
    }

    /// The text the action types.
    #[must_use]
    pub fn text(&self) -> String {
        self.characters
            .iter()
            .map(|character| {
                let letter = character.key.name().unwrap_or("?");
                if character.shift {
                    letter.to_ascii_uppercase()
                } else {
                    letter.to_string()
                }
            })
            .collect()
    }
}

/// A command to run when the key is pressed.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CommandAction {
    /// The program to run.
    pub program: String,
    /// The arguments of the program.
    pub args: Vec<String>,
}

impl CommandAction {
    /// The action that runs a command.
    ///
    /// # Errors
    ///
    /// Returns an error when the program is empty or holds a NUL.
    pub fn new(program: &str, args: Vec<String>) -> Result<Self> {
        let program = program.trim();
        if program.is_empty() {
            return Err(Error::InvalidConfig("a command needs a program".to_string()));
        }
        if program.contains('\0') || args.iter().any(|arg| arg.contains('\0')) {
            return Err(Error::InvalidConfig("a command cannot hold a NUL byte".to_string()));
        }
        Ok(Self {
            program: program.to_string(),
            args,
        })
    }
}

/// What a bound key does.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Action {
    /// Act as another key.
    Key(InputKey),
    /// Press the keys in order on press, release them in reverse order on release.
    Combo(Vec<InputKey>),
    /// Type a text, one character at a time.
    Text(TextAction),
    /// Play a recorded sequence of keystrokes.
    Macro(Vec<ScriptStep>),
    /// Run a command.
    Command(CommandAction),
}

impl Action {
    /// The keys this action presses, in press order.
    ///
    /// A text, a macro and a command press no key of their own: the remapper plays them itself.
    pub fn outputs(&self) -> Vec<InputKey> {
        match self {
            Action::Key(key) => vec![*key],
            Action::Combo(keys) => keys.clone(),
            Action::Text(_) | Action::Macro(_) | Action::Command(_) => Vec::new(),
        }
    }

    /// Whether the action is one the remapper plays over time.
    #[must_use]
    pub fn is_script(&self) -> bool {
        matches!(self, Action::Text(_) | Action::Macro(_))
    }
}

/// Source key to action, validated on construction.
#[derive(Clone, Debug, Default)]
pub struct BindingSet {
    map: HashMap<InputKey, Action>,
}

impl BindingSet {
    /// Build from `(source, action)` pairs, rejecting duplicate sources (e.g. two aliases of one key),
    /// self-mappings, empty or over-long chords and chords that repeat a key.
    pub fn from_pairs(pairs: impl IntoIterator<Item = (InputKey, Action)>) -> Result<Self> {
        let mut map = HashMap::new();
        for (source, action) in pairs {
            validate(source, &action)?;
            if map.insert(source, action).is_some() {
                return Err(Error::InvalidConfig(format!(
                    "key '{source}' is bound more than once (aliases of the same key?)"
                )));
            }
        }
        Ok(BindingSet { map })
    }

    /// The action bound to `key`, if any.
    pub fn get(&self, key: InputKey) -> Option<&Action> {
        self.map.get(&key)
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    /// Bindings sorted by source key code, for stable display.
    pub fn sorted(&self) -> Vec<(InputKey, &Action)> {
        let mut all: Vec<_> = self.map.iter().map(|(k, a)| (*k, a)).collect();
        all.sort_by_key(|(k, _)| *k);
        all
    }

    /// Every key some binding can emit (the virtual device must be able to produce these).
    pub fn output_keys(&self) -> Vec<InputKey> {
        let mut keys: Vec<InputKey> = self.map.values().flat_map(Action::outputs).collect();
        keys.sort();
        keys.dedup();
        keys
    }
}

fn validate(source: InputKey, action: &Action) -> Result<()> {
    match action {
        Action::Key(target) if *target == source => {
            Err(Error::InvalidConfig(format!("key '{source}' is bound to itself")))
        }
        Action::Key(_) => Ok(()),
        Action::Combo(keys) => {
            if keys.is_empty() {
                return Err(Error::InvalidConfig(format!("key '{source}' has an empty combo")));
            }
            if keys.len() > MAX_COMBO_LEN {
                return Err(Error::InvalidConfig(format!(
                    "combo for '{source}' has {} keys; the limit is {MAX_COMBO_LEN}",
                    keys.len()
                )));
            }
            if keys.as_slice() == [source] {
                return Err(Error::InvalidConfig(format!("key '{source}' is bound to itself")));
            }
            for (i, key) in keys.iter().enumerate() {
                if keys[..i].contains(key) {
                    return Err(Error::InvalidConfig(format!(
                        "combo for '{source}' repeats key '{key}'"
                    )));
                }
            }
            Ok(())
        }
        Action::Text(text) => {
            if text.characters.is_empty() {
                return Err(Error::InvalidConfig(format!(
                    "the text macro of '{source}' types nothing"
                )));
            }
            Ok(())
        }
        Action::Macro(steps) => {
            if steps.is_empty() {
                return Err(Error::InvalidConfig(format!("the macro of '{source}' plays nothing")));
            }
            for step in steps {
                if step.keys.is_empty() {
                    return Err(Error::InvalidConfig(format!(
                        "a step of the macro of '{source}' holds no key"
                    )));
                }
                if step.keys.len() > MAX_COMBO_LEN {
                    return Err(Error::InvalidConfig(format!(
                        "a step of the macro of '{source}' holds {} keys; the limit is {MAX_COMBO_LEN}",
                        step.keys.len()
                    )));
                }
                for (i, key) in step.keys.iter().enumerate() {
                    if step.keys[..i].contains(key) {
                        return Err(Error::InvalidConfig(format!(
                            "a step of the macro of '{source}' repeats key '{key}'"
                        )));
                    }
                }
            }
            Ok(())
        }
        Action::Command(command) => {
            if command.program.is_empty() {
                return Err(Error::InvalidConfig(format!("the command of '{source}' runs nothing")));
            }
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn k(name: &str) -> InputKey {
        InputKey::parse(name).unwrap()
    }

    #[test]
    fn accepts_key_and_combo() {
        let set = BindingSet::from_pairs([
            (k("caps_lock"), Action::Key(k("esc"))),
            (k("f13"), Action::Combo(vec![k("left_ctrl"), k("c")])),
        ])
        .unwrap();
        assert_eq!(set.len(), 2);
        assert_eq!(set.get(k("caps_lock")), Some(&Action::Key(k("esc"))));
        assert_eq!(set.output_keys().len(), 3);
    }

    #[test]
    fn rejects_self_binding() {
        assert!(BindingSet::from_pairs([(k("a"), Action::Key(k("a")))]).is_err());
        assert!(BindingSet::from_pairs([(k("a"), Action::Combo(vec![k("a")]))]).is_err());
    }

    #[test]
    fn allows_combo_that_contains_source_among_others() {
        assert!(BindingSet::from_pairs([(k("a"), Action::Combo(vec![k("left_ctrl"), k("a")]))]).is_ok());
    }

    #[test]
    fn rejects_empty_long_and_repeating_combos() {
        assert!(BindingSet::from_pairs([(k("a"), Action::Combo(vec![]))]).is_err());
        let long = vec![k("b"), k("c"), k("d"), k("e"), k("f")];
        assert!(BindingSet::from_pairs([(k("a"), Action::Combo(long))]).is_err());
        assert!(BindingSet::from_pairs([(k("a"), Action::Combo(vec![k("b"), k("b")]))]).is_err());
    }

    #[test]
    fn rejects_duplicate_sources() {
        let err = BindingSet::from_pairs([(k("esc"), Action::Key(k("a"))), (k("escape"), Action::Key(k("b")))])
            .unwrap_err()
            .to_string();
        assert!(err.contains("more than once"), "{err}");
    }

    #[test]
    fn a_text_macro_carries_its_characters() {
        let text = TextAction::new("ciao!", Duration::from_millis(20), Duration::from_millis(30)).expect("the text");
        assert_eq!(text.characters.len(), 5);
        assert!(text.characters[4].shift, "the exclamation mark needs shift");
        assert!(!text.characters[0].shift);
        // The text presses no key of its own: the remapper types it.
        let action = Action::Text(text);
        assert!(action.outputs().is_empty());
        assert!(action.is_script());
    }

    #[test]
    fn a_text_the_layout_cannot_type_is_refused() {
        let error =
            TextAction::new("€", Duration::from_millis(20), Duration::from_millis(20)).expect_err("the euro sign");
        assert!(error.to_string().contains("cannot type"), "{error}");
        assert!(TextAction::new("", Duration::from_millis(20), Duration::from_millis(20)).is_err());
    }

    #[test]
    fn a_command_carries_its_program_and_arguments() {
        let command = CommandAction::new("notify-send", vec!["hello".to_string()]).expect("the command");
        assert_eq!(command.program, "notify-send");
        assert_eq!(command.args, vec!["hello".to_string()]);
        assert!(CommandAction::new("  ", vec![]).is_err());
        assert!(CommandAction::new("a\0b", vec![]).is_err());
    }
}
