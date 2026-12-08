//! Optional key remapper: rewrite a SteelSeries keyboard's key events and re-emit them.
//!
//! The key table, bindings and state machine are plain Rust and compile everywhere (config
//! validation and `opengg remap list` need them). Only the evdev/uinput layer is behind the `remap`
//! feature and Linux. [EXPERIMENTAL] Never run against real hardware as of this change.

pub mod binding;
pub mod keys;
pub mod remapper;
pub mod text;

#[cfg(all(feature = "remap", target_os = "linux"))]
pub mod linux;

pub use binding::{
    Action, BindingSet, CommandAction, DEFAULT_TEXT_HOLD_MS, DEFAULT_TEXT_PAUSE_MS, MAX_COMBO_LEN, MAX_TEXT_LEN,
    TextAction,
};
pub use keys::InputKey;
pub use remapper::{ESCAPE_CHORD, Effect, KeyEvent, KeyValue, Remapper, RemapperConfig, ScriptStep};
pub use text::Character;
