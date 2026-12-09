//! Accent lighting (the Windows accent, or the desktop accent on Linux) runs on the backend, even when the window
//! is hidden.

use tauri::State;
#[cfg(any(target_os = "windows", target_os = "linux"))]
use tauri::{Emitter, Manager};

use super::lighting::{EffectChoice, LightingPanel};
use super::{AppState, LightingState, lighting_state};
use crate::device_state::Lighting;
use crate::rgb::Color;

fn paint_accent(panel: &mut LightingPanel, rgb: [u8; 3], force: bool) -> bool {
    let color = Color::new(rgb[0], rgb[1], rgb[2]);
    if !force && panel.choice == EffectChoice::Static && panel.color == color {
        return false;
    }
    panel.clear_per_key();
    panel.choice = EffectChoice::Static;
    panel.color = color;
    panel.apply(panel.effect(), panel.brightness);
    true
}

#[tauri::command]
pub(super) fn set_follow_accent(state: State<'_, AppState>, enabled: bool) -> Result<LightingState, String> {
    if enabled && !cfg!(any(target_os = "windows", target_os = "linux")) {
        return Err("Following the system accent is only available on Windows and Linux".to_string());
    }
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    let accent = if enabled {
        Some(super::appearance::read_system_accent().ok_or("The system accent colour is unavailable")?)
    } else {
        None
    };
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    let accent: Option<[u8; 3]> = None;

    let mut panel = state.lighting.lock().map_err(|_| "Lighting is unavailable")?;
    let mut config = state.config.lock().map_err(|_| "Configuration is unavailable")?;
    // This keyboard only: every other keyboard keeps its own choice.
    super::save_settings(&panel, &mut config, |settings| {
        settings.follow_accent = enabled;
        if enabled {
            settings.external = false;
        }
    })?;
    if let Some(accent) = accent {
        if let (Some(daemon), Some(keyboard)) = (&state.daemon, panel.keyboard.as_ref()) {
            let _ = daemon.send(Lighting::External {
                device: keyboard.device_id().clone(),
                external: false,
            });
        }
        paint_accent(&mut panel, accent, true);
    }
    drop(config);
    drop(panel);
    Ok(lighting_state(&state))
}

#[cfg(any(target_os = "windows", target_os = "linux"))]
pub(super) fn start(app: &tauri::AppHandle) {
    let app = app.clone();
    // A dedicated thread avoids WebView timer throttling in the tray.
    std::thread::Builder::new()
        .name("opengg-accent-lighting".into())
        .spawn(move || {
            let mut was_active = false;
            loop {
                let state = app.state::<AppState>();
                let changed = {
                    // Keep the same lock order as the lighting commands.
                    let mut panel = state.lighting.lock().expect("the lighting lock");
                    let config = state.config.lock().expect("the config lock");
                    // The keyboard the window drives, with its own choice.
                    let settings = super::settings_of(&panel, &config);
                    let active = panel.is_open() && settings.follow_accent && !settings.external;
                    let changed = if active {
                        super::appearance::read_system_accent()
                            .is_some_and(|rgb| paint_accent(&mut panel, rgb, !was_active))
                    } else {
                        false
                    };
                    was_active = active;
                    changed
                };
                if changed {
                    let _ = app.emit("accent-lighting-changed", lighting_state(&state));
                }
                std::thread::sleep(std::time::Duration::from_secs(2));
            }
        })
        .expect("the accent lighting thread");
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
pub(super) fn start(_app: &tauri::AppHandle) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accent_applies_static_colour_and_preserves_brightness() {
        let mut panel = LightingPanel::empty(None);
        panel.choice = EffectChoice::Wave;
        panel.brightness = 37;
        assert!(paint_accent(&mut panel, [12, 34, 56], false));
        assert_eq!(panel.choice, EffectChoice::Static);
        assert_eq!(panel.color, Color::new(12, 34, 56));
        assert_eq!(panel.brightness, 37);
        assert!(!panel.animating);
    }

    #[test]
    fn unchanged_colour_does_not_repaint_unless_resuming() {
        let mut panel = LightingPanel::empty(None);
        assert!(paint_accent(&mut panel, [12, 34, 56], false));
        assert!(!paint_accent(&mut panel, [12, 34, 56], false));
        assert!(paint_accent(&mut panel, [12, 34, 56], true));
        assert!(paint_accent(&mut panel, [56, 34, 12], false));
    }

    #[test]
    fn existing_config_defaults_to_manual_lighting_and_roundtrips_preference() {
        let mut config: crate::config::LightingConfig = toml::from_str("external = false").unwrap();
        assert!(!config.follow_accent);
        config.follow_accent = true;
        let saved = toml::to_string(&config).unwrap();
        let loaded: crate::config::LightingConfig = toml::from_str(&saved).unwrap();
        assert!(loaded.follow_accent);
        assert!(!loaded.external);
    }
}
