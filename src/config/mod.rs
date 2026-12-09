//! Configuration management for SteelSeries GG.

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

use crate::input::{Action, BindingSet, CommandAction, InputKey, ScriptStep, TextAction};
use crate::{Error, Result};

/// USB polling rate configuration.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct PollRateConfig {
    /// Mouse polling rate in Hz (125, 250, 500, 1000, 2000, or 4000)
    pub mouse_hz: Option<u32>,

    /// Keyboard polling rate in Hz (125, 250, 500, 1000, 2000, or 4000)
    pub keyboard_hz: Option<u32>,
}

/// Manual override for HID control-endpoint selection.
///
/// Auto-detection ranks HID collections by usage page (see
/// `devices::STEELSERIES_CONTROL_USAGE_PAGE`); this lets a user pin the exact collection when
/// auto-detection picks the wrong one on hardware the ranking hasn't been verified against.
/// Both fields default to `None`, in which case auto-detection runs unchanged.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct DeviceConfig {
    /// Pin the control endpoint to an exact HID path (as reported by `opengg devices`).
    /// Takes priority over `control_usage_page` when both are set.
    pub control_path: Option<String>,

    /// Pin the control endpoint to a usage page, e.g. `0xFFC0`.
    pub control_usage_page: Option<u16>,
}

/// A binding target in `[remap.bindings]`: one key name, an array of key names for a chord, a text to
/// type or a command to run.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(untagged)]
pub enum BindingTarget {
    /// One key name.
    Key(String),
    /// An array of key names: the chord the key emits.
    Combo(Vec<String>),
    /// A text to type, GG's text macro.
    Text(TextTarget),
    /// A recorded macro, GG's keypress macro.
    Macro(MacroTarget),
    /// A command to run, GG's launch application and its OS shortcuts.
    Command(CommandTarget),
}

/// A text to type, as `[remap.bindings]` holds it.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct TextTarget {
    /// The text to type.
    pub text: String,
    /// How long a character is held, in milliseconds.
    #[serde(default = "default_text_hold_ms")]
    pub hold_ms: u16,
    /// How long the remapper waits between two characters, in milliseconds.
    #[serde(default = "default_text_pause_ms")]
    pub pause_ms: u16,
}

/// The default time a character of a text macro is held.
fn default_text_hold_ms() -> u16 {
    crate::input::DEFAULT_TEXT_HOLD_MS
}

/// The default pause between two characters of a text macro.
fn default_text_pause_ms() -> u16 {
    crate::input::DEFAULT_TEXT_PAUSE_MS
}

/// A command to run, as `[remap.bindings]` holds it.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct CommandTarget {
    /// The program and its arguments.
    pub command: Vec<String>,
}

/// A recorded macro, as `[remap.bindings]` holds it.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MacroTarget {
    /// The steps of the macro, in the order they are played.
    #[serde(rename = "macro")]
    pub steps: Vec<MacroStepTarget>,
}

/// One step of a recorded macro.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct MacroStepTarget {
    /// The names of the keys the step holds down together.
    pub keys: Vec<String>,
    /// How long the keys stay down, in milliseconds.
    #[serde(default = "default_text_hold_ms")]
    pub hold_ms: u16,
    /// How long the remapper waits after the step, in milliseconds.
    #[serde(default = "default_text_pause_ms")]
    pub pause_ms: u16,
}

/// USB product id as written in the config: an integer or a hex string such as `"0x1628"`.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(untagged)]
pub enum ProductIdSetting {
    Number(u16),
    Hex(String),
}

/// Key remapper settings.
///
/// A binding maps a key to what it does: another key, a chord, a text to type or a command to run.
/// The last two are the actions GG's engine performs on Windows; the remapper performs them here.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct RemapConfig {
    /// Only grab keyboards with this USB product id; all SteelSeries keyboards when unset.
    pub device: Option<ProductIdSetting>,

    /// Source key name to the target it does: a key name, an array of key names (a chord, at most
    /// `input::MAX_COMBO_LEN` keys), a text to type or a command to run.
    pub bindings: BTreeMap<String, BindingTarget>,
}

impl RemapConfig {
    /// Parse and check the product id filter.
    pub fn product_id(&self) -> Result<Option<u16>> {
        match &self.device {
            None => Ok(None),
            Some(ProductIdSetting::Number(id)) => Ok(Some(*id)),
            Some(ProductIdSetting::Hex(text)) => {
                let digits = text.trim();
                let digits = digits
                    .strip_prefix("0x")
                    .or_else(|| digits.strip_prefix("0X"))
                    .unwrap_or(digits);
                u16::from_str_radix(digits, 16)
                    .map(Some)
                    .map_err(|_| Error::InvalidConfig(format!("remap.device '{text}' is not a hex USB product id")))
            }
        }
    }

    /// Resolve every key name and validate the bindings.
    pub fn bindings(&self) -> Result<BindingSet> {
        let mut pairs = Vec::with_capacity(self.bindings.len());
        for (source, target) in &self.bindings {
            let action = match target {
                BindingTarget::Key(name) => Action::Key(InputKey::parse(name)?),
                BindingTarget::Combo(names) => {
                    Action::Combo(names.iter().map(|n| InputKey::parse(n)).collect::<Result<_>>()?)
                }
                BindingTarget::Text(text) => Action::Text(TextAction::new(
                    &text.text,
                    Duration::from_millis(u64::from(text.hold_ms)),
                    Duration::from_millis(u64::from(text.pause_ms)),
                )?),
                BindingTarget::Command(command) => {
                    let Some((program, args)) = command.command.split_first() else {
                        return Err(Error::InvalidConfig(format!(
                            "the command bound to '{source}' runs nothing"
                        )));
                    };
                    Action::Command(CommandAction::new(program, args.to_vec())?)
                }
                BindingTarget::Macro(macro_target) => {
                    let steps = macro_target
                        .steps
                        .iter()
                        .map(|step| {
                            let keys = step
                                .keys
                                .iter()
                                .map(|name| InputKey::parse(name))
                                .collect::<Result<Vec<_>>>()?;
                            Ok(ScriptStep {
                                keys,
                                hold: Duration::from_millis(u64::from(step.hold_ms)),
                                pause: Duration::from_millis(u64::from(step.pause_ms)),
                            })
                        })
                        .collect::<Result<Vec<_>>>()?;
                    Action::Macro(steps)
                }
            };
            pairs.push((InputKey::parse(source)?, action));
        }
        BindingSet::from_pairs(pairs)
    }

    /// Check everything a load can reject: the product id and the bindings.
    pub fn validate(&self) -> Result<()> {
        self.product_id()?;
        self.bindings().map(|_| ())
    }
}

/// Lighting settings.
///
/// These two are the defaults of a device that has no `[devices."…"]` section of its own; each device keeps its
/// own once it is set in the window.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct LightingConfig {
    /// Another program manages the lights (OpenRGB, for one).
    ///
    /// opengg then leaves them alone: it does not paint them, and the window
    /// says so instead of offering controls that would not work.
    pub external: bool,
    /// Follow the system accent (Windows, or the desktop's on Linux) while the desktop app runs (including in the tray).
    pub follow_accent: bool,
}

/// The settings of one device, kept apart from every other device's: `[devices."1038:1640"]`.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct DeviceSettings {
    /// Another program manages this device's lights.
    pub external: bool,
    /// This device's lights follow the system accent.
    pub follow_accent: bool,
    /// What the window last painted on it.
    pub lighting: Option<WindowLighting>,
}

/// The lighting the window holds for one device.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct WindowLighting {
    /// The effect, as the window names it (`static`, `breathing`, `wave`, …).
    pub effect: String,
    pub color: [u8; 3],
    pub second: [u8; 3],
    /// Cycles per second.
    pub speed: f32,
    /// Percent.
    pub brightness: u8,
}

/// The key of a device in `[devices]`: vendor and product ID, and the serial number when the device has one, so
/// two keyboards of one model stay apart.
pub fn device_key(vendor_id: u16, product_id: u16, serial_number: Option<&str>) -> String {
    match serial_number.map(str::trim).filter(|serial| !serial.is_empty()) {
        Some(serial) => format!("{vendor_id:04x}:{product_id:04x}:{serial}"),
        None => format!("{vendor_id:04x}:{product_id:04x}"),
    }
}

/// Application configuration.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct Config {
    /// GameSense server settings
    pub gamesense: GameSenseConfig,

    /// Audio mixer settings
    #[cfg(feature = "audio")]
    pub audio: AudioConfig,

    /// Default profile name
    pub default_profile: Option<String>,

    /// Enable debug logging
    pub debug: bool,

    /// Unsafe mode: lift the whitelist, so every device gets the support the project inherited for it, untested
    /// on hardware, persistent writes included (see `devices::whitelist`). Off unless the user turns it on.
    #[serde(default)]
    pub unsafe_mode: bool,

    /// USB polling rate settings
    pub poll_rate: PollRateConfig,

    /// Manual HID device selection override
    pub device: DeviceConfig,

    /// Key remapper settings (`opengg remap`, needs the `remap` feature to run)
    #[serde(default)]
    pub remap: RemapConfig,

    /// System statistics producer settings
    #[serde(default)]
    pub stats: StatsConfig,

    /// Lighting settings
    #[serde(default)]
    pub lighting: LightingConfig,

    /// The settings of each device, by [`device_key`]
    #[serde(default)]
    pub devices: BTreeMap<String, DeviceSettings>,
}

impl Config {
    /// The settings of one device: its own section, or the defaults of `[lighting]` when it has none yet.
    pub fn device(&self, key: &str) -> DeviceSettings {
        self.devices.get(key).cloned().unwrap_or(DeviceSettings {
            external: self.lighting.external,
            follow_accent: self.lighting.follow_accent,
            lighting: None,
        })
    }

    /// Change the settings of one device, starting from what [`Config::device`] answers.
    pub fn update_device(&mut self, key: &str, change: impl FnOnce(&mut DeviceSettings)) {
        let mut settings = self.device(key);
        change(&mut settings);
        self.devices.insert(key.to_string(), settings);
    }
}

/// System statistics producer configuration.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct StatsConfig {
    /// Publish the system statistics as GameSense events
    pub enabled: bool,

    /// How often the machine is sampled, in seconds
    pub poll_interval_secs: u64,

    /// How often the screen of a device is refreshed, in seconds
    ///
    /// This is how often the picture on the panel is written again with the
    /// figures of the moment.
    pub screen_interval_secs: u64,

    /// How often the statistic on the screen changes, in seconds
    ///
    /// GG holds every event of its System Monitor for five seconds before it
    /// shows the next one.
    #[serde(default = "default_screen_switch_secs")]
    pub screen_switch_secs: u64,

    /// The profile slot the screen picture is written into
    pub screen_slot: u8,

    /// What the screen showed when the user last chose: the OLED page's Off, Monitor or Image. OpenGG starts in it.
    #[serde(default)]
    pub screen_mode: ScreenMode,

    /// The statistic Monitor shows: `auto` (the cycle) or one event (`UPDATE-CPU-STATS`, …)
    #[serde(default = "default_screen_event")]
    pub screen_event: String,

    /// The picture Image shows, 640 bytes row by row (128 × 40, one bit per pixel) as hex; none until one is drawn
    #[serde(default)]
    pub screen_image: Option<String>,

    /// Image shows the animation kept in `oled-animation.bin` beside `config.toml`, not `screen_image`
    #[serde(default)]
    pub screen_animated: bool,
}

/// What the screen of a keyboard shows: the OLED page's three modes.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ScreenMode {
    /// The keyboard's own screen: OpenGG draws nothing.
    Off,
    /// The System Monitor statistics.
    #[default]
    Monitor,
    /// The picture drawn on the OLED page.
    Image,
}

fn default_screen_event() -> String {
    "auto".to_string()
}

/// The picture of [`StatsConfig::screen_image`]: `None` when there is none or it is not 640 bytes of hex.
pub fn decode_screen_image(text: &str) -> Option<Vec<u8>> {
    if text.len() != 1280 || !text.is_ascii() {
        return None;
    }
    (0..640)
        .map(|index| u8::from_str_radix(&text[index * 2..index * 2 + 2], 16).ok())
        .collect()
}

/// Where the animation of the OLED page is kept: its pictures of 640 bytes one after the other.
pub fn screen_animation_path() -> Option<PathBuf> {
    Config::config_dir().map(|dir| dir.join("oled-animation.bin"))
}

/// The pictures of a kept animation: `None` when there is none, or the file is not whole pictures.
pub fn load_screen_animation() -> Option<Vec<Vec<u8>>> {
    split_screen_animation(&std::fs::read(screen_animation_path()?).ok()?)
}

/// Keep an animation for the next start.
pub fn save_screen_animation(frames: &[Vec<u8>]) -> std::io::Result<()> {
    let path = screen_animation_path().ok_or_else(|| std::io::Error::other("no configuration folder"))?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, frames.concat())
}

fn split_screen_animation(bytes: &[u8]) -> Option<Vec<Vec<u8>>> {
    if bytes.is_empty() || !bytes.len().is_multiple_of(640) {
        return None;
    }
    Some(bytes.chunks(640).map(<[u8]>::to_vec).collect())
}

/// The text [`StatsConfig::screen_image`] holds for a picture.
pub fn encode_screen_image(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

impl Default for StatsConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            poll_interval_secs: crate::stats::DEFAULT_POLL_INTERVAL_SECS,
            screen_interval_secs: 1,
            screen_switch_secs: default_screen_switch_secs(),
            screen_slot: 1,
            screen_mode: ScreenMode::default(),
            screen_event: default_screen_event(),
            screen_image: None,
            screen_animated: false,
        }
    }
}

/// How long a statistic stays on the screen of a device.
fn default_screen_switch_secs() -> u64 {
    5
}

/// GameSense server configuration.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct GameSenseConfig {
    /// Enable GameSense HTTP server
    pub enabled: bool,

    /// Server bind address
    pub bind_address: String,

    /// Server port (default: 27301)
    pub port: u16,
}

impl Default for GameSenseConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            bind_address: "127.0.0.1".to_string(),
            port: 27301,
        }
    }
}

/// Audio mixer configuration.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[cfg(feature = "audio")]
pub struct AudioConfig {
    /// Enable audio mixer
    pub enabled: bool,

    /// Default master volume (0.0 - 1.0)
    pub master_volume: f32,

    /// Channel volumes
    pub channels: ChannelVolumes,
}

#[cfg(feature = "audio")]
impl Default for AudioConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            master_volume: 1.0,
            channels: ChannelVolumes::default(),
        }
    }
}

/// Individual channel volume settings.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[cfg(feature = "audio")]
pub struct ChannelVolumes {
    pub game: f32,
    pub chat: f32,
    pub media: f32,
    pub aux: f32,
    pub mic: f32,
}

#[cfg(feature = "audio")]
impl Default for ChannelVolumes {
    fn default() -> Self {
        Self {
            game: 1.0,
            chat: 1.0,
            media: 1.0,
            aux: 1.0,
            mic: 1.0,
        }
    }
}

impl Config {
    /// Get the configuration directory path.
    pub fn config_dir() -> Option<PathBuf> {
        ProjectDirs::from("com", "opengg", "opengg").map(|dirs| dirs.config_dir().to_path_buf())
    }

    /// Get the config file path.
    pub fn config_path() -> Option<PathBuf> {
        Self::config_dir().map(|dir| dir.join("config.toml"))
    }

    fn legacy_config_path() -> Option<PathBuf> {
        ProjectDirs::from("com", "steelseries-gg", "ssgg").map(|dirs| dirs.config_dir().join("config.toml"))
    }

    /// Load configuration from file asynchronously, or return default if not found.
    pub async fn load_async() -> Result<Self> {
        let path = match Self::config_path() {
            Some(p) => p,
            None => return Ok(Self::default()),
        };

        let content = match tokio::fs::read_to_string(&path).await {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => match Self::legacy_config_path() {
                Some(legacy) => tokio::fs::read_to_string(legacy).await,
                None => return Ok(Self::default()),
            },
            result => result,
        };
        match content {
            Ok(content) => {
                let config: Config = toml::from_str(&content)?;
                config.remap.validate()?;
                Ok(config)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.into()),
        }
    }

    /// Load configuration from file, or return default if not found.
    pub fn load() -> Result<Self> {
        let path = match Self::config_path() {
            Some(p) => p,
            None => return Ok(Self::default()),
        };

        let content = match std::fs::read_to_string(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => match Self::legacy_config_path() {
                Some(legacy) => match std::fs::read_to_string(legacy) {
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
                    result => result?,
                },
                None => return Ok(Self::default()),
            },
            result => result?,
        };
        let config: Config = toml::from_str(&content)?;
        config.remap.validate()?;
        Ok(config)
    }

    /// Save configuration to file asynchronously.
    pub async fn save_async(&self) -> Result<()> {
        let config = self.clone();
        tokio::task::spawn_blocking(move || config.save())
            .await
            .map_err(|e| crate::error::Error::Other(e.to_string()))?
    }

    /// Save configuration to file.
    pub fn save(&self) -> Result<()> {
        let dir = match Self::config_dir() {
            Some(d) => d,
            None => return Err("Could not determine config directory".into()),
        };

        #[cfg(unix)]
        {
            use std::fs;
            use std::os::unix::fs::{DirBuilderExt, PermissionsExt};

            match fs::symlink_metadata(&dir) {
                // Path does not exist: create securely with 0o700.
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir)?;
                }
                // Path exists: ensure it's a real directory and tighten permissions.
                Ok(metadata) => {
                    if !metadata.file_type().is_dir() {
                        return Err("Config directory path is not a directory".into());
                    }

                    let perms = metadata.permissions();
                    // If any group/other bits are set, tighten to 0o700.
                    if perms.mode() & 0o077 != 0 {
                        let mut new_perms = perms;
                        new_perms.set_mode(0o700);
                        fs::set_permissions(&dir, new_perms)?;
                    }
                }
                // Any other I/O error while inspecting metadata is propagated.
                Err(e) => return Err(e.into()),
            }
        }
        #[cfg(not(unix))]
        {
            std::fs::create_dir_all(&dir)?;
        }

        let path = dir.join("config.toml");
        let content = toml::to_string_pretty(self).map_err(|e| e.to_string())?;

        #[cfg(unix)]
        {
            use std::io::Write;
            use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};

            // Refuse to operate on a symlinked config file.
            if let Ok(metadata) = std::fs::symlink_metadata(&path) {
                if metadata.file_type().is_symlink() {
                    return Err("Refusing to write config.toml because it is a symlink".into());
                }
            }

            let mut options = std::fs::OpenOptions::new();
            options
                .write(true)
                .create(true)
                .truncate(true)
                .mode(0o600)
                .custom_flags(libc::O_NOFOLLOW);

            // Set file creation mode to 600 (rw-------) without following symlinks.
            let mut file = match options.open(&path) {
                Ok(file) => file,
                Err(err) => {
                    // ELOOP indicates a symlink in the path when O_NOFOLLOW is set.
                    if err.raw_os_error() == Some(libc::ELOOP) {
                        return Err("Refusing to write config.toml because it is (or contains) a symlink".into());
                    }
                    return Err(err.into());
                }
            };

            // Ensure permissions are 600 even if file already existed.
            let mut perms = file.metadata()?.permissions();
            perms.set_mode(0o600);
            file.set_permissions(perms)?;
            file.write_all(content.as_bytes())?;
        }
        #[cfg(not(unix))]
        {
            std::fs::write(&path, content)?;
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn unsafe_mode_is_off_unless_the_user_turns_it_on() {
        assert!(!Config::default().unsafe_mode);
        let written_before: String = toml::to_string(&Config::default())
            .unwrap()
            .lines()
            .filter(|line| !line.starts_with("unsafe_mode"))
            .collect::<Vec<_>>()
            .join(
                "
",
            );
        let old: Config = toml::from_str(&written_before).unwrap();
        assert!(
            !old.unsafe_mode,
            "a config.toml written before the setting keeps the whitelist"
        );
        let saved = toml::to_string(&Config {
            unsafe_mode: true,
            ..Config::default()
        })
        .unwrap();
        assert!(toml::from_str::<Config>(&saved).unwrap().unsafe_mode);
    }

    #[test]
    fn each_device_keeps_its_own_settings() {
        let mut config = Config::default();
        let full = device_key(0x1038, 0x1640, None);
        let tkl = device_key(0x1038, 0x1642, Some("ABC"));
        assert_eq!(tkl, "1038:1642:ABC");
        config.update_device(&full, |settings| settings.external = true);
        assert!(config.device(&full).external);
        assert!(!config.device(&tkl).external, "another device is not touched");
        config.lighting.follow_accent = true;
        assert!(
            config.device(&tkl).follow_accent,
            "a device without a section takes the defaults"
        );
        assert!(
            !config.device(&full).follow_accent,
            "a device with a section keeps its own"
        );
        let text = toml::to_string(&config).unwrap();
        let back: Config = toml::from_str(&text).unwrap();
        assert_eq!(back.device(&full), config.device(&full));
    }

    use super::*;

    fn remap_from(toml_text: &str) -> RemapConfig {
        toml::from_str::<RemapConfig>(toml_text).unwrap()
    }

    #[test]
    fn config_without_remap_section_defaults_to_empty() {
        let full = toml::to_string_pretty(&Config::default()).unwrap();
        let without = full.split("[remap").next().unwrap();
        assert!(!without.contains("remap"));
        let parsed: Config = toml::from_str(without).unwrap();
        assert_eq!(parsed.remap, RemapConfig::default());
        assert!(parsed.remap.bindings.is_empty());
        assert!(parsed.remap.validate().is_ok());
    }

    #[test]
    fn config_without_stats_section_defaults_to_the_default_poll_interval() {
        let full = toml::to_string_pretty(&Config::default()).unwrap();
        let without = full.split("[stats").next().unwrap();
        assert!(!without.contains("stats"));
        let parsed: Config = toml::from_str(without).unwrap();
        assert!(parsed.stats.enabled);
        assert_eq!(parsed.stats.poll_interval_secs, 1);
        assert_eq!(parsed.stats.screen_interval_secs, 1);
        assert_eq!(parsed.stats.screen_switch_secs, 5);
    }

    #[test]
    fn stats_section_round_trips_through_config() {
        let config = Config {
            stats: StatsConfig {
                enabled: false,
                poll_interval_secs: 5,
                screen_interval_secs: 20,
                screen_switch_secs: 5,
                screen_slot: 2,
                screen_mode: ScreenMode::Image,
                screen_event: "UPDATE-CPU-STATS".to_string(),
                screen_image: Some(encode_screen_image(&[0xA5; 640])),
                screen_animated: false,
            },
            ..Config::default()
        };
        let text = toml::to_string_pretty(&config).unwrap();
        let back: Config = toml::from_str(&text).unwrap();
        assert!(!back.stats.enabled);
        assert_eq!(back.stats.screen_mode, ScreenMode::Image);
        assert_eq!(back.stats.screen_event, "UPDATE-CPU-STATS");
        assert_eq!(
            back.stats.screen_image.as_deref().and_then(decode_screen_image),
            Some(vec![0xA5; 640])
        );
        assert!(decode_screen_image("zz").is_none());
        assert_eq!(split_screen_animation(&[1; 1280]).map(|frames| frames.len()), Some(2));
        assert!(split_screen_animation(&[1; 641]).is_none());
        // A config written before the screen settings starts on Monitor, the cycle.
        let old: StatsConfig = toml::from_str(
            "enabled = true
poll_interval_secs = 2
screen_interval_secs = 1
screen_slot = 1
",
        )
        .unwrap();
        assert_eq!(old.screen_mode, ScreenMode::Monitor);
        assert_eq!(old.screen_event, "auto");
        assert_eq!(back.stats.poll_interval_secs, 5);
        assert_eq!(back.stats.screen_switch_secs, 5);
    }

    #[test]
    fn remap_section_round_trips_through_config() {
        let config = Config {
            remap: remap_from(
                r#"
            device = "0x1628"
            [bindings]
            caps_lock = "esc"
            f13 = ["left_ctrl", "c"]
            "#,
            ),
            ..Config::default()
        };
        let text = toml::to_string_pretty(&config).unwrap();
        let back: Config = toml::from_str(&text).unwrap();
        assert_eq!(back.remap, config.remap);
        assert_eq!(back.remap.product_id().unwrap(), Some(0x1628));
        assert_eq!(back.remap.bindings().unwrap().len(), 2);
    }

    #[test]
    fn a_text_and_a_command_are_bound_like_the_other_targets() {
        let remap = remap_from(
            r#"
            [bindings]
            f13 = { text = "ciao", hold_ms = 30, pause_ms = 40 }
            f14 = { command = ["notify-send", "ciao"] }
            "#,
        );
        let bindings = remap.bindings().expect("the bindings");
        assert_eq!(bindings.len(), 2);
        let text = bindings.get(InputKey::parse("f13").unwrap()).expect("the text");
        let Action::Text(text) = text else {
            panic!("the binding is not a text");
        };
        assert_eq!(text.characters.len(), 4);
        assert_eq!(text.hold, Duration::from_millis(30));
        assert_eq!(text.pause, Duration::from_millis(40));
        let command = bindings.get(InputKey::parse("f14").unwrap()).expect("the command");
        let Action::Command(command) = command else {
            panic!("the binding is not a command");
        };
        assert_eq!(command.program, "notify-send");
        assert_eq!(command.args, vec!["ciao".to_string()]);
    }

    #[test]
    fn a_text_the_layout_cannot_type_is_refused_by_the_config() {
        let remap = remap_from(
            r#"
            [bindings]
            f13 = { text = "€" }
            "#,
        );
        assert!(remap.bindings().is_err());
        assert!(remap.validate().is_err());
    }

    #[test]
    fn a_command_without_a_program_is_refused() {
        let remap = remap_from(
            r#"
            [bindings]
            f13 = { command = [] }
            "#,
        );
        assert!(remap.bindings().is_err());
    }

    #[test]
    fn a_recorded_macro_is_bound_like_the_other_targets() {
        let remap = remap_from(
            r#"
            [bindings]
            f13 = { macro = [
                { keys = ["left_ctrl", "c"], hold_ms = 30, pause_ms = 10 },
                { keys = ["v"] },
            ] }
            "#,
        );
        let bindings = remap.bindings().expect("the bindings");
        let action = bindings.get(InputKey::parse("f13").unwrap()).expect("the macro");
        let Action::Macro(steps) = action else {
            panic!("the binding is not a macro");
        };
        assert_eq!(steps.len(), 2);
        assert_eq!(steps[0].keys.len(), 2);
        assert_eq!(steps[0].hold, Duration::from_millis(30));
        assert_eq!(steps[0].pause, Duration::from_millis(10));
        // The defaults of a step that does not name them.
        assert_eq!(steps[1].hold, Duration::from_millis(20));
    }

    #[test]
    fn product_id_accepts_integer_and_hex_forms() {
        assert_eq!(remap_from("device = 5672").product_id().unwrap(), Some(5672));
        assert_eq!(remap_from("device = \"1628\"").product_id().unwrap(), Some(0x1628));
        assert_eq!(remap_from("device = \"0X1612\"").product_id().unwrap(), Some(0x1612));
        assert_eq!(remap_from("").product_id().unwrap(), None);
        assert!(remap_from("device = \"zz\"").product_id().is_err());
        assert!(remap_from("device = \"0x12345\"").product_id().is_err());
    }

    #[test]
    fn validation_rejects_bad_bindings() {
        let bad = [
            "[bindings]\nnot_a_key = \"esc\"",
            "[bindings]\ncaps_lock = \"nope\"",
            "[bindings]\ncaps_lock = \"caps_lock\"",
            "[bindings]\ncaps_lock = []",
            "[bindings]\ncaps_lock = [\"a\", \"b\", \"c\", \"d\", \"e\"]",
            "[bindings]\nesc = \"a\"\nescape = \"b\"",
        ];
        for text in bad {
            assert!(remap_from(text).validate().is_err(), "{text}");
        }
    }

    #[test]
    fn validation_error_names_the_offender() {
        let err = remap_from("[bindings]\ncapslokc = \"esc\"")
            .validate()
            .unwrap_err()
            .to_string();
        assert!(err.contains("capslokc"), "{err}");
    }

    #[test]
    fn valid_bindings_resolve_to_actions() {
        let set = remap_from("[bindings]\nCaps_Lock = \"ESC\"\nf13 = [\"left_ctrl\", \"c\"]")
            .bindings()
            .unwrap();
        let caps = InputKey::parse("caps_lock").unwrap();
        assert_eq!(set.get(caps), Some(&Action::Key(InputKey::parse("esc").unwrap())));
    }
}
