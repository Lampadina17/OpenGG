//! The window: a Tauri one.
//!
//! The page is HTML and CSS, and the glass of the system is behind it (the
//! acrylic of Windows 11). The Rust side answers the calls of the page: the
//! keyboard, the lighting, the profile and its bindings.

mod accent_lighting;
pub mod actuation;
mod app_icon;

mod appearance;

mod display;

pub mod keymap;
pub mod lighting;

mod blocking;

#[cfg(target_os = "linux")]
pub mod autostart;
#[cfg(target_os = "linux")]
pub mod service;
mod settings;
#[cfg(target_os = "linux")]
pub mod single_instance;

mod system_monitor;
pub mod tables;

use std::sync::{Arc, Mutex};

use serde::Serialize;
use serde_json::{Value, json};
use tauri::{Manager, State};

use crate::config::Config;
use crate::device_state::Lighting;
use crate::devices::DeviceManager;
use crate::screen::ScreenBitmap;

use lighting::{EffectChoice, LightingPanel};

/// The state the commands work on.
pub struct AppState {
    /// The devices. The manager is not `Sync`, so it is behind a lock.
    manager: Mutex<DeviceManager>,
    /// The lighting of the keyboard.
    lighting: Mutex<LightingPanel>,
    /// The daemon that owns the lighting, when it runs behind the window.
    daemon: Option<tokio::sync::mpsc::UnboundedSender<Lighting>>,
    /// The configuration of the program.
    config: Mutex<Config>,
    /// OS telemetry only; independent of the device manager and profile document.
    system_monitor: Arc<Mutex<Option<system_monitor::Monitor>>>,
    /// The OLED image the window holds for each keyboard, by its `[devices]` key.
    oled_image: Mutex<std::collections::HashMap<String, ScreenBitmap>>,
    /// The animation the OLED page holds, read from `oled-animation.bin` the first time it is asked for.
    oled_animation: Mutex<Option<Vec<Vec<u8>>>>,
}

impl AppState {
    /// The `[devices]` key of the keyboard the window drives; `""` when there is none.
    fn device_key(&self) -> String {
        self.lighting
            .lock()
            .ok()
            .and_then(|lighting| lighting.device_key().map(str::to_string))
            .unwrap_or_default()
    }
}

impl AppState {
    /// Build the state of the window.
    pub fn new(manager: DeviceManager, daemon: Option<tokio::sync::mpsc::UnboundedSender<Lighting>>) -> Self {
        let config = Config::load().unwrap_or_default();
        let mut lighting = LightingPanel::open(&manager, daemon.clone(), None);
        restore_settings(&mut lighting, &config);
        Self {
            manager: Mutex::new(manager),
            lighting: Mutex::new(lighting),
            daemon,
            config: Mutex::new(config),
            system_monitor: Arc::new(Mutex::new(None)),
            oled_image: Mutex::new(std::collections::HashMap::new()),
            oled_animation: Mutex::new(None),
        }
    }
}

#[tauri::command]
async fn system_monitor_snapshot(
    state: State<'_, AppState>,
    gpu: Option<String>,
) -> Result<system_monitor::Snapshot, String> {
    let monitor = Arc::clone(&state.system_monitor);
    tauri::async_runtime::spawn_blocking(move || {
        let mut monitor = monitor
            .lock()
            .map_err(|_| "System monitor is unavailable".to_string())?;
        Ok(monitor
            .get_or_insert_with(system_monitor::Monitor::new)
            .snapshot(gpu.as_deref()))
    })
    .await
    .map_err(|error| format!("System monitor sampling failed: {error}"))?
}

/// Explicit user consent before launching the bundled elevated sensor setup.
#[tauri::command]
async fn enable_cpu_sensors(confirmed: bool) -> Result<(), String> {
    if !confirmed {
        return Err("CPU sensor activation requires confirmation".to_string());
    }
    #[cfg(target_os = "windows")]
    {
        tauri::async_runtime::spawn_blocking(crate::stats::enable_cpu_sensors)
            .await
            .map_err(|error| error.to_string())?
            .map_err(|error| error.to_string())
    }
    #[cfg(not(target_os = "windows"))]
    {
        Err("CPU sensor setup is only needed on Windows".to_string())
    }
}

/// Whether the CPU sensor helper starts without a UAC prompt: "off", "on", "outdated", or "unsupported" away from
/// Windows.
#[tauri::command]
async fn cpu_sensor_task() -> Result<Value, String> {
    #[cfg(target_os = "windows")]
    {
        let task = tauri::async_runtime::spawn_blocking(crate::stats::sensor_task)
            .await
            .map_err(|error| error.to_string())?;
        Ok(json!(task))
    }
    #[cfg(not(target_os = "windows"))]
    {
        Ok(json!("unsupported"))
    }
}

/// Turn the task on or off: the user's click is the consent, Windows asks once with UAC.
#[tauri::command]
async fn set_cpu_sensor_task(on: bool) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        tauri::async_runtime::spawn_blocking(move || crate::stats::set_sensor_task(on))
            .await
            .map_err(|error| error.to_string())?
            .map_err(|error| error.to_string())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = on;
        Err("CPU sensor setup is only needed on Windows".to_string())
    }
}

/// Open only the official PawnIO website after an explicit click in the WebView popup.
#[tauri::command]
async fn open_pawnio_website() -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        tauri::async_runtime::spawn_blocking(|| {
            use windows_sys::Win32::UI::Shell::ShellExecuteW;
            use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

            let operation: Vec<u16> = "open".encode_utf16().chain(Some(0)).collect();
            let website: Vec<u16> = "https://pawnio.eu/".encode_utf16().chain(Some(0)).collect();
            // SAFETY: both fixed strings are NUL-terminated and live for the synchronous call.
            // There are no user-controlled arguments, working directory or executable paths.
            // "open" uses the default browser, not elevation or an installer.
            let result = unsafe {
                ShellExecuteW(
                    std::ptr::null_mut(),
                    operation.as_ptr(),
                    website.as_ptr(),
                    std::ptr::null(),
                    std::ptr::null(),
                    SW_SHOWNORMAL,
                )
            };
            if result as isize <= 32 {
                return Err("Windows could not open the official PawnIO website.".to_string());
            }
            Ok(())
        })
        .await
        .map_err(|error| error.to_string())?
    }
    #[cfg(not(target_os = "windows"))]
    {
        Err("PawnIO setup is only needed on Windows.".to_string())
    }
}

/// The lighting, as the page sees it.
#[derive(Clone, Serialize)]
struct LightingState {
    effect: EffectChoice,
    color: [u8; 3],
    second: [u8; 3],
    speed: f32,
    brightness: u8,
    /// Another program manages the lights: opengg does not paint them.
    external: bool,
    follow_accent: bool,
    accent_supported: bool,
    /// What the last call said.
    message: Option<String>,
}

/// Everything the page needs to draw itself.
#[derive(Serialize)]
struct PageState {
    /// The keyboard the window drives.
    keyboard: Option<String>,
    /// How many zones it paints.
    zones: usize,
    per_key_editor: bool,
    /// Whether the keyboard is on the whitelist (tested end to end: the Apex Pro Gen 3 (2024, `0x1640`)). Any
    /// other keyboard gets the lighting, and its OLED in unsafe mode (`oled` below); Keybind stays greyed out and a
    /// banner says why.
    full_support: bool,
    /// Whether the OLED tab is on: always on the tested keyboard, on another keyboard with a known OLED family only
    /// in unsafe mode (`devices::keyboards::oled::oled_allowed`).
    oled: bool,
    /// The USB product ID of the keyboard the window drives.
    keyboard_pid: Option<u16>,
    /// Unsafe mode: the whitelist is lifted (see `devices::whitelist`).
    unsafe_mode: bool,
    /// The lighting.
    lighting: LightingState,
    /// The board and the names.
    board: Value,
    /// The SteelSeries devices that are connected.
    devices: Vec<Value>,
}

/// The lighting, as the page sees it.
/// The settings of the keyboard the window drives: its own `[devices]` section, or the `[lighting]` defaults.
fn settings_of(lighting: &LightingPanel, config: &Config) -> crate::config::DeviceSettings {
    match lighting.device_key() {
        Some(key) => config.device(key),
        None => crate::config::DeviceSettings {
            external: config.lighting.external,
            follow_accent: config.lighting.follow_accent,
            lighting: None,
        },
    }
}

/// Take back what the window last painted on the keyboard it just opened.
fn restore_settings(lighting: &mut LightingPanel, config: &Config) {
    if let Some(saved) = settings_of(lighting, config).lighting {
        lighting.restore(&saved);
    }
}

/// Change the settings of the keyboard the window drives, and save them.
fn save_settings(
    lighting: &LightingPanel,
    config: &mut Config,
    change: impl FnOnce(&mut crate::config::DeviceSettings),
) -> Result<(), String> {
    let Some(key) = lighting.device_key() else {
        return Ok(());
    };
    let mut next = config.clone();
    next.update_device(key, change);
    next.save().map_err(|reason| reason.to_string())?;
    *config = next;
    Ok(())
}

fn lighting_state(state: &AppState) -> LightingState {
    let lighting = state.lighting.lock().expect("the lighting lock");
    let config = state.config.lock().expect("the config lock");
    let settings = settings_of(&lighting, &config);
    LightingState {
        effect: lighting.choice,
        color: [lighting.color.r, lighting.color.g, lighting.color.b],
        second: [lighting.second.r, lighting.second.g, lighting.second.b],
        speed: lighting.speed,
        brightness: lighting.brightness,
        external: settings.external,
        follow_accent: settings.follow_accent,
        accent_supported: cfg!(any(target_os = "windows", target_os = "linux")),
        message: lighting.last_message().map(str::to_string),
    }
}

/// Everything the page needs to draw itself.
#[tauri::command]
fn page_state(state: State<'_, AppState>) -> PageState {
    let lighting = state.lighting.lock().expect("the lighting lock");
    let keyboard = lighting.keyboard_name().map(str::to_string);
    let zones = lighting.keyboard.as_ref().map(|k| k.zone_count()).unwrap_or(1);
    let per_key_editor = lighting.keyboard.as_ref().is_some_and(|k| k.per_key_editor());
    drop(lighting);
    let full_support = keyboard_product_id(&state).is_some_and(crate::devices::whitelist::is_tested_keyboard);
    PageState {
        keyboard,
        zones,
        per_key_editor,
        full_support,
        oled: keyboard_product_id(&state).is_some_and(crate::devices::keyboards::oled::oled_allowed),
        keyboard_pid: keyboard_product_id(&state),
        unsafe_mode: crate::devices::whitelist::unsafe_mode(),
        lighting: lighting_state(&state),
        board: board_json(),
        devices: devices_json(&state),
    }
}

/// The SteelSeries devices that are connected, one entry per device.
fn devices_json(state: &AppState) -> Vec<Value> {
    let manager = state.manager.lock().expect("the manager lock");
    let mut list: Vec<Value> = Vec::new();
    for kind in [
        crate::devices::DeviceType::Keyboard,
        crate::devices::DeviceType::Headset,
        crate::devices::DeviceType::Mouse,
        crate::devices::DeviceType::Unknown,
    ] {
        for info in manager.devices_by_type(kind) {
            list.push(json!({
                "name": info.name,
                "type": kind.to_string(),
                "vid": info.vendor_id,
                "pid": info.product_id,
                "support": support_of(kind, info.product_id),
            }));
        }
    }
    list
}

/// Look for the devices again: the ones plugged in since appear, the ones unplugged go. When the keyboard the window
/// drives is gone, the window lets go of it (`lost` names it) and the page goes back to the Devices page; plugged
/// in again, its card comes back and opens it anew.
#[tauri::command]
fn refresh_devices(state: State<'_, AppState>) -> Result<Value, String> {
    let connected: Vec<u16> = {
        let mut manager = state.manager.lock().map_err(|_| "the device manager is busy")?;
        manager.refresh().map_err(|e| e.to_string())?;
        manager
            .devices_by_type(crate::devices::DeviceType::Keyboard)
            .iter()
            .map(|info| info.product_id)
            .collect()
    };
    let mut lost = None;
    {
        let mut lighting = state.lighting.lock().map_err(|_| "the lighting is busy")?;
        let gone = lighting
            .keyboard
            .as_ref()
            .is_some_and(|keyboard| !connected.contains(&keyboard.product_id()));
        if gone {
            lost = lighting.keyboard_name().map(str::to_string);
            lighting.send(lighting::LightingOp::Stop);
            *lighting = LightingPanel::empty(state.daemon.clone());
        }
    }
    Ok(json!({ "devices": devices_json(&state), "lost": lost }))
}

/// The board, as the page draws it.
fn board_json() -> Value {
    let rows: Vec<Value> = tables::LAYOUT_ROWS
        .iter()
        .map(|row| {
            json!({
                "y": row.y,
                "keys": row.keys.iter().map(|key| json!({
                    "hid": key.hid,
                    "gap": key.gap,
                    "w": key.width,
                    "h": key.height,
                    "label": tables::board_label(key.hid),
                })).collect::<Vec<Value>>(),
            })
        })
        .collect();
    json!({ "rows": rows })
}

/// Paint the keyboard with the effect the page holds.
#[tauri::command]
fn set_lighting(
    state: State<'_, AppState>,
    effect: EffectChoice,
    color: [u8; 3],
    second: [u8; 3],
    speed: f32,
    brightness: u8,
) -> Result<LightingState, String> {
    let mut lighting = state.lighting.lock().expect("the lighting lock");
    let mut config = state.config.lock().expect("the config lock");
    let settings = settings_of(&lighting, &config);
    if settings.external {
        return Err("Another program manages the lighting".to_string());
    }
    if !settings.follow_accent {
        lighting.choice = effect;
        lighting.color = crate::rgb::Color::new(color[0], color[1], color[2]);
    }
    lighting.second = crate::rgb::Color::new(second[0], second[1], second[2]);
    lighting.speed = speed.clamp(0.05, lighting::MAX_SPEED);
    lighting.brightness = brightness.min(100);
    let effect = lighting.effect();
    let brightness = lighting.brightness;
    lighting.apply(effect, brightness);
    // This keyboard's own lighting: kept for it alone.
    let saved = lighting.saved();
    if let Err(reason) = save_settings(&lighting, &mut config, |settings| settings.lighting = Some(saved)) {
        tracing::warn!("Could not keep the lighting of the keyboard: {reason}");
    }
    drop(config);
    drop(lighting);
    Ok(lighting_state(&state))
}

/// [EXPERIMENTAL] Apply a user-confirmed per-key frame, without writing the on-board profile.
#[tauri::command]
async fn set_per_key_lighting(state: State<'_, AppState>, colors: Vec<(u8, [u8; 3], f32)>) -> Result<(), String> {
    if colors.is_empty() || colors.len() > 128 {
        return Err("Select between 1 and 128 keys".to_string());
    }
    if colors
        .iter()
        .any(|(_, _, x)| !x.is_finite() || !(0.0..=1.0).contains(x))
    {
        return Err("Invalid key position".to_string());
    }
    let target = {
        let lighting = state
            .lighting
            .lock()
            .map_err(|_| "Lighting is unavailable".to_string())?;
        let config = state
            .config
            .lock()
            .map_err(|_| "Configuration is unavailable".to_string())?;
        let settings = settings_of(&lighting, &config);
        if settings.external {
            return Err("Another program manages the lighting".to_string());
        }
        if settings.follow_accent {
            return Err("Disable Follow Windows accent before editing individual keys".to_string());
        }
        lighting.per_key_target()
    };
    lighting::apply_per_key(
        target.keyboard.ok_or_else(|| "No keyboard connected".to_string())?,
        target.daemon,
        target.worker,
        colors,
    )
    .await
}

/// Hand the lights over to another program, or take them back.
#[tauri::command]
fn set_external(state: State<'_, AppState>, external: bool) -> Result<LightingState, String> {
    let mut lighting = state.lighting.lock().expect("the lighting lock");
    let Some(device) = lighting.keyboard.as_ref().map(|keyboard| keyboard.device_id().clone()) else {
        return Err("No keyboard is connected".to_string());
    };
    {
        // This keyboard only: every other keyboard keeps its own choice.
        let mut config = state.config.lock().expect("the config lock");
        save_settings(&lighting, &mut config, |settings| {
            settings.external = external;
            if external {
                settings.follow_accent = false;
            }
        })?;
    }
    if let Some(daemon) = &state.daemon {
        let _ = daemon.send(Lighting::External { device, external });
    }
    if external {
        lighting.send(lighting::LightingOp::Stop);
        lighting.animating = false;
    }
    drop(lighting);
    Ok(lighting_state(&state))
}

/// The colours the effect paints right now, for the preview.
#[tauri::command]
fn preview(state: State<'_, AppState>) -> Vec<[u8; 3]> {
    let mut lighting = state.lighting.lock().expect("the lighting lock");
    lighting
        .preview_colors()
        .into_iter()
        .map(|color| [color.r, color.g, color.b])
        .collect()
}

/// The USB product ID of the keyboard the window drives: the one picked on the Devices page, or the first one.
fn keyboard_product_id(state: &AppState) -> Option<u16> {
    state
        .lighting
        .lock()
        .ok()?
        .keyboard
        .as_ref()
        .map(|keyboard| keyboard.product_id())
}

/// How far OpenGG drives a device: `full` on the whitelist, `unsafe` off it but worked on, in unsafe mode,
/// `lighting` for another keyboard, `none` otherwise.
fn support_of(kind: crate::devices::DeviceType, product_id: u16) -> &'static str {
    use crate::devices::{DeviceType, is_detect_only, whitelist};
    match kind {
        DeviceType::Keyboard if whitelist::is_tested_keyboard(product_id) => "full",
        DeviceType::Keyboard if is_detect_only(product_id) => "none",
        DeviceType::Keyboard if whitelist::is_allowed_keyboard(product_id) => "unsafe",
        DeviceType::Keyboard => "lighting",
        DeviceType::Headset if whitelist::is_tested_headset(product_id) => "full",
        DeviceType::Mouse if whitelist::is_tested_mouse(product_id) => "full",
        DeviceType::Headset if whitelist::is_allowed_headset(product_id) => "unsafe",
        DeviceType::Mouse if whitelist::is_allowed_mouse(product_id) => "unsafe",
        _ => "none",
    }
}

/// Turn unsafe mode on or off, for the window, and in `config.toml` for the daemon and the CLI. The keyboard the
/// window drives is opened again, so it gets (or loses) its inherited support at once.
#[tauri::command]
fn set_unsafe_mode(state: State<'_, AppState>, on: bool) -> Result<PageState, String> {
    if !on {
        // The inherited screens the user chose go back to their keyboards first, while unsafe mode still opens them.
        let chosen: Vec<u16> = crate::devices::keyboards::oled::take_chosen()
            .into_iter()
            .filter(|pid| !crate::devices::whitelist::is_tested_keyboard(*pid))
            .collect();
        display::release_inherited(&state, &chosen);
    }
    {
        let mut config = state.config.lock().map_err(|_| "the settings are busy")?;
        config.unsafe_mode = on;
        config.save().map_err(|e| e.to_string())?;
    }
    crate::devices::whitelist::set_unsafe_mode(on);
    if let Some(product_id) = keyboard_product_id(&state) {
        reopen_keyboard(&state, product_id)?;
    }
    Ok(page_state(state))
}

/// Open a keyboard for the window, with the settings it held, in place of the one it drives.
fn reopen_keyboard(state: &State<'_, AppState>, product_id: u16) -> Result<(), String> {
    let opened = {
        let mut manager = state.manager.lock().map_err(|_| "the device manager is busy")?;
        manager.refresh().map_err(|e| e.to_string())?;
        LightingPanel::open(&manager, state.daemon.clone(), Some(product_id))
    };
    if opened.keyboard.as_ref().map(|keyboard| keyboard.product_id()) != Some(product_id) {
        return Err(format!("the keyboard 0x{product_id:04X} could not be opened"));
    }
    // Each keyboard keeps its own settings: the one opened takes back what it held.
    let mut opened = opened;
    if let Ok(config) = state.config.lock() {
        restore_settings(&mut opened, &config);
    }
    let mut lighting = state.lighting.lock().map_err(|_| "the lighting is busy")?;
    lighting.send(lighting::LightingOp::Stop);
    *lighting = opened;
    Ok(())
}

/// Drive another keyboard: the one picked on the Devices page. Opens it, as the window opened the first one at
/// start; the effect the window held goes with it.
#[tauri::command]
fn select_keyboard(state: State<'_, AppState>, product_id: u16) -> Result<PageState, String> {
    if keyboard_product_id(&state) != Some(product_id) {
        reopen_keyboard(&state, product_id)?;
    }
    Ok(page_state(state))
}

/// The live OLED image.
#[tauri::command]
fn oled(state: State<'_, AppState>) -> Result<Value, String> {
    let picture = current_oled_picture(&state)?;
    let mut pixels = Vec::with_capacity(picture.data().len() * 8);
    for y in 0..crate::screen::SCREEN_HEIGHT {
        for x in 0..crate::screen::SCREEN_WIDTH {
            pixels.push(picture.pixel(x, y));
        }
    }
    let frames = current_oled_animation(&state)?.map(|frames| {
        frames
            .iter()
            .map(|frame| crate::config::encode_screen_image(frame))
            .collect::<Vec<_>>()
    });
    Ok(json!({
        "width": crate::screen::SCREEN_WIDTH,
        "height": crate::screen::SCREEN_HEIGHT,
        "pixels": pixels,
        // The animation Image shows, when it shows one: each picture as the hex of `screen_image`.
        "frames": frames,
    }))
}

/// Update the daemon's live image. Never deploys a profile.
#[tauri::command]
async fn set_oled(state: State<'_, AppState>, pixels: Vec<bool>) -> Result<(), String> {
    if pixels.len() != crate::screen::SCREEN_WIDTH * crate::screen::SCREEN_HEIGHT {
        return Err("OLED image must contain 128 × 40 pixels".to_string());
    }
    let mut picture = ScreenBitmap::new();
    for y in 0..crate::screen::SCREEN_HEIGHT {
        for x in 0..crate::screen::SCREEN_WIDTH {
            let index = y * crate::screen::SCREEN_WIDTH + x;
            picture.set_pixel(x, y, pixels.get(index).copied().unwrap_or(false));
        }
    }
    let port = state
        .config
        .lock()
        .map_err(|_| "Configuration is unavailable")?
        .gamesense
        .port;
    // The user drives the OLED of this keyboard: an inherited one may now be painted (unsafe mode permitting).
    if let Some(product_id) = keyboard_product_id(&state) {
        crate::devices::keyboards::oled::choose(product_id);
    }
    display::control(
        port,
        Some(crate::gamesense::DisplayControl::Image {
            bytes: picture.data().to_vec(),
        }),
    )
    .await?;
    let image = crate::config::encode_screen_image(picture.data());
    let key = state.device_key();
    state
        .oled_image
        .lock()
        .map_err(|_| "OLED image is unavailable")?
        .insert(key, picture);
    // The drawing outlives the session: Image shows it again when OpenGG starts.
    *state
        .oled_animation
        .lock()
        .map_err(|_| "OLED animation is unavailable")? = None;
    save_screen_choice(&state, |stats| {
        stats.screen_mode = crate::config::ScreenMode::Image;
        stats.screen_image = Some(image);
        stats.screen_animated = false;
    })
}

/// The animation Image shows, when the user's last picture is one.
fn current_oled_animation(state: &AppState) -> Result<Option<Vec<Vec<u8>>>, String> {
    let animated = state
        .config
        .lock()
        .map_err(|_| "Configuration is unavailable")?
        .stats
        .screen_animated;
    if !animated {
        return Ok(None);
    }
    let mut held = state
        .oled_animation
        .lock()
        .map_err(|_| "OLED animation is unavailable")?;
    if held.is_none() {
        *held = crate::config::load_screen_animation();
    }
    Ok(held.clone())
}

/// Play an animation on the screen: GG's animated GIF, one picture every 100 ms, from the first again after the
/// last. Each picture is the hex of `screen_image`. Never deploys a profile.
#[tauri::command]
async fn set_oled_animation(state: State<'_, AppState>, frames: Vec<String>) -> Result<(), String> {
    if frames.is_empty() || frames.len() > crate::gamesense::ANIMATION_MAX_FRAMES {
        return Err(format!(
            "An animation holds 1 to {} pictures",
            crate::gamesense::ANIMATION_MAX_FRAMES
        ));
    }
    let frames = frames
        .iter()
        .map(|frame| crate::config::decode_screen_image(frame).ok_or("A picture is not 128 × 40 pixels"))
        .collect::<Result<Vec<_>, _>>()?;
    let port = state
        .config
        .lock()
        .map_err(|_| "Configuration is unavailable")?
        .gamesense
        .port;
    // The user drives the OLED of this keyboard: an inherited one may now be painted (unsafe mode permitting).
    if let Some(product_id) = keyboard_product_id(&state) {
        crate::devices::keyboards::oled::choose(product_id);
    }
    display::control(
        port,
        Some(crate::gamesense::DisplayControl::Animation { frames: frames.clone() }),
    )
    .await?;
    crate::config::save_screen_animation(&frames).map_err(|error| format!("Could not keep the animation: {error}"))?;
    // The editor shows the first picture when the animation is not playing.
    let first = crate::gamesense::DisplayControl::Image {
        bytes: frames[0].clone(),
    }
    .picture();
    if let Some(first) = first {
        let key = state.device_key();
        state
            .oled_image
            .lock()
            .map_err(|_| "OLED image is unavailable")?
            .insert(key, first);
    }
    *state
        .oled_animation
        .lock()
        .map_err(|_| "OLED animation is unavailable")? = Some(frames);
    save_screen_choice(&state, |stats| {
        stats.screen_mode = crate::config::ScreenMode::Image;
        stats.screen_animated = true;
    })
}

fn current_oled_picture(state: &AppState) -> Result<ScreenBitmap, String> {
    let key = state.device_key();
    if let Some(picture) = state
        .oled_image
        .lock()
        .map_err(|_| "OLED image is unavailable")?
        .get(&key)
        .cloned()
    {
        return Ok(picture);
    }
    // The picture drawn in an earlier session, as `[stats]` keeps it.
    let saved = state
        .config
        .lock()
        .map_err(|_| "Configuration is unavailable")?
        .stats
        .screen_image
        .clone();
    Ok(saved
        .as_deref()
        .and_then(crate::config::decode_screen_image)
        .and_then(|bytes| crate::gamesense::DisplayControl::Image { bytes }.picture())
        .unwrap_or_default())
}

/// Keep the user's choice of screen in `[stats]`, so OpenGG starts in it next time. Only a change is saved.
fn save_screen_choice(state: &AppState, change: impl FnOnce(&mut crate::config::StatsConfig)) -> Result<(), String> {
    let mut config = state.config.lock().map_err(|_| "Configuration is unavailable")?;
    let mut next = config.clone();
    change(&mut next.stats);
    let same = next.stats.screen_mode == config.stats.screen_mode
        && next.stats.screen_event == config.stats.screen_event
        && next.stats.screen_image == config.stats.screen_image
        && next.stats.screen_animated == config.stats.screen_animated;
    if !same {
        next.save().map_err(|reason| reason.to_string())?;
        *config = next;
    }
    Ok(())
}

/// The page's name of a mode and screen, as the OLED tabs use them.
fn mode_answer(control: &crate::gamesense::DisplayControl) -> Value {
    match control {
        crate::gamesense::DisplayControl::Monitor => json!({"mode": "monitor", "screen": "auto"}),
        crate::gamesense::DisplayControl::Keyboard => json!({"mode": "keyboard", "screen": "auto"}),
        crate::gamesense::DisplayControl::Screen { event } => json!({"mode": "monitor", "screen": event.event()}),
        crate::gamesense::DisplayControl::Image { .. } | crate::gamesense::DisplayControl::Animation { .. } => {
            json!({"mode": "profile", "screen": "auto"})
        }
    }
}

/// The screen as the user last chose it. The daemon is set to it too: a daemon of its own may still be in the Off
/// the window left it in when it closed.
#[tauri::command]
async fn oled_mode(state: State<'_, AppState>) -> Result<Value, String> {
    let (port, saved) = {
        let config = state.config.lock().map_err(|_| "Configuration is unavailable")?;
        (
            config.gamesense.port,
            crate::gamesense::DisplayControl::from_saved(&config.stats),
        )
    };
    if let Some(picture) = saved.picture() {
        let key = state.device_key();
        state
            .oled_image
            .lock()
            .map_err(|_| "OLED image is unavailable")?
            .entry(key)
            .or_insert(picture);
    }
    let answer = mode_answer(&saved);
    display::control(port, Some(saved)).await?;
    Ok(answer)
}

#[tauri::command]
async fn set_oled_mode(state: State<'_, AppState>, mode: String, screen: Option<String>) -> Result<(), String> {
    use crate::config::ScreenMode;
    let event = screen.unwrap_or_else(|| "auto".to_string());
    let (control, saved) = match mode.as_str() {
        "monitor" => (display::monitor_control(&event)?, ScreenMode::Monitor),
        "profile" => (
            match current_oled_animation(&state)? {
                Some(frames) => crate::gamesense::DisplayControl::Animation { frames },
                None => crate::gamesense::DisplayControl::Image {
                    bytes: current_oled_picture(&state)?.data().to_vec(),
                },
            },
            ScreenMode::Image,
        ),
        "keyboard" => (crate::gamesense::DisplayControl::Keyboard, ScreenMode::Off),
        _ => return Err("Unknown OLED mode".to_string()),
    };
    let port = state
        .config
        .lock()
        .map_err(|_| "Configuration is unavailable")?
        .gamesense
        .port;
    // The user drives the OLED of this keyboard: an inherited one may now be painted (unsafe mode permitting).
    if let Some(product_id) = keyboard_product_id(&state) {
        crate::devices::keyboards::oled::choose(product_id);
    }
    display::control(port, Some(control)).await?;
    save_screen_choice(&state, |stats| {
        stats.screen_mode = saved;
        if saved == ScreenMode::Monitor {
            stats.screen_event = event;
        }
    })
}

/// Set the daemon's screen to the user's last choice once the window starts: a daemon of its own may still be in
/// the Off the window left it in when it closed. The daemon inside the window already starts in it.
fn restore_screen_choice(app: &tauri::AppHandle) {
    let (port, saved) = {
        let state = app.state::<AppState>();
        let Ok(config) = state.config.lock() else {
            return;
        };
        (
            config.gamesense.port,
            crate::gamesense::DisplayControl::from_saved(&config.stats),
        )
    };
    tauri::async_runtime::spawn(async move {
        // The daemon's server may still be starting.
        for _ in 0..10 {
            if display::control(port, Some(saved.clone())).await.is_ok() {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        }
    });
}

/// Bring the window back.
fn show_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.set_focus();
    }
}

/// How the window starts.
#[derive(Default)]
pub struct Launch {
    /// Start hidden, with only the tray icon: the Linux login entry (`opengg gui --tray`).
    pub tray: bool,
    /// Linux: where a second `opengg gui` asks this window to come forward.
    #[cfg(target_os = "linux")]
    pub instance: Option<std::os::unix::net::UnixListener>,
}

/// Run the window.
///
/// `daemon` is the channel to the daemon: the daemon owns the lighting while it runs, so the window tells it
/// what to paint.
pub fn run(daemon: Option<tokio::sync::mpsc::UnboundedSender<Lighting>>, launch: Launch) -> crate::Result<()> {
    let manager = DeviceManager::new()?;
    let state = AppState::new(manager, daemon);

    let mut builder = tauri::Builder::default()
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            display::oled_display_snapshot,
            appearance::system_accent,
            page_state,
            set_lighting,
            set_per_key_lighting,
            set_external,
            select_keyboard,
            refresh_devices,
            set_unsafe_mode,
            accent_lighting::set_follow_accent,
            preview,
            oled,
            set_oled,
            oled_mode,
            set_oled_mode,
            set_oled_animation,
            system_monitor_snapshot,
            enable_cpu_sensors,
            cpu_sensor_task,
            set_cpu_sensor_task,
            open_pawnio_website,
            keymap::keymap_info,
            keymap::keymap_read,
            keymap::keymap_write,
            keymap::keymap_switch,
            settings::settings_state,
            settings::set_autostart,
            settings::restart_service,
            settings::set_daemon_settings,
        ]);

    // The tray icon: the window hides itself, and the icon brings it back.
    builder = builder
        .setup(move |app| {
            // The window is created hidden (`tauri.conf.json`), so a start in the tray shows nothing at all.
            if !launch.tray {
                show_window(app.handle());
            }
            #[cfg(target_os = "linux")]
            if let Some(listener) = launch.instance {
                single_instance::listen(listener, app.handle().clone());
            }
            accent_lighting::start(app.handle());
            restore_screen_choice(app.handle());
            use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
            use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder};

            let show = MenuItem::with_id(app.handle(), "show", "Open window", true, None::<&str>)?;
            let quit = MenuItem::with_id(app.handle(), "quit", "Quit", true, None::<&str>)?;
            let separator = PredefinedMenuItem::separator(app.handle())?;
            let menu = Menu::with_items(app.handle(), &[&show, &separator, &quit])?;

            let tray = TrayIconBuilder::with_id(app_icon::TRAY_ID)
                .menu(&menu)
                .tooltip("OpenGG")
                .icon(app_icon::initial_tray_icon(app.handle()));
            tray.on_menu_event(|app, event| match event.id().as_ref() {
                "show" => show_window(app),
                "quit" => app.exit(0),
                _ => {}
            })
            .on_tray_icon_event(|tray, event| {
                if let tauri::tray::TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
                {
                    show_window(tray.app_handle());
                }
            })
            .build(app)?;
            app_icon::apply(app.handle());
            Ok(())
        })
        .on_window_event(|window, event| match event {
            // Closing the window hides it: the app keeps running in the tray.
            tauri::WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                let _ = window.hide();
            }
            // Light or dark mode changed: the icons follow the taskbar.
            tauri::WindowEvent::ThemeChanged(_) => app_icon::apply(window.app_handle()),
            _ => {}
        });

    let app = builder
        .build(tauri::generate_context!())
        .map_err(|e| crate::Error::Other(format!("the window could not be opened: {e}")))?;
    app.run(|app, event| {
        if let tauri::RunEvent::Exit = event {
            #[cfg(target_os = "linux")]
            single_instance::release();
            if let Err(error) = display::reset_on_exit(&app.state::<AppState>()) {
                tracing::warn!("Could not restore the keyboard display on exit: {error}");
            }
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    #[tokio::test]
    async fn libre_sensor_setup_requires_confirmation_before_any_privileged_action() {
        assert!(super::enable_cpu_sensors(false).await.is_err());
    }
}
