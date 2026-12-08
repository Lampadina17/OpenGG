//! The icon of the tray and of the window, black or white to suit the taskbar.
//!
//! The artwork is one colour on a transparent background, so a single icon disappears on a taskbar of the
//! same colour. `src-tauri/icons/black/` and `src-tauri/icons/white/` hold the two sets, made from
//! `src-tauri/icons/opengg.svg` by `tools/icons/make_icons.py`; the executable and the installer take the white
//! `icon.ico`, which reads on Explorer's dark theme.

use tauri::image::Image;
use tauri::{AppHandle, Manager};

/// The id the tray icon is built with.
pub const TRAY_ID: &str = "main";

fn tray_icon(light_taskbar: bool) -> Image<'static> {
    if light_taskbar {
        tauri::include_image!("src-tauri/icons/black/32x32.png")
    } else {
        tauri::include_image!("src-tauri/icons/white/32x32.png")
    }
}

fn window_icon(light_taskbar: bool) -> Image<'static> {
    if light_taskbar {
        tauri::include_image!("src-tauri/icons/black/256x256.png")
    } else {
        tauri::include_image!("src-tauri/icons/white/256x256.png")
    }
}

/// Whether the taskbar is light. Windows keeps the taskbar's mode apart from the apps' mode
/// (`SystemUsesLightTheme`); elsewhere, and if the value cannot be read, the window's theme decides.
fn light_taskbar(app: &AppHandle) -> bool {
    if let Some(light) = system_uses_light_theme() {
        return light;
    }
    app.get_webview_window("main")
        .and_then(|window| window.theme().ok())
        .is_some_and(|theme| theme == tauri::Theme::Light)
}

/// The icon for the taskbar's colour now: white on a dark taskbar, black on a light one.
pub fn initial_tray_icon(app: &AppHandle) -> Image<'static> {
    tray_icon(light_taskbar(app))
}

/// Set the tray and window icons to suit the taskbar. Called at start and when the theme changes.
pub fn apply(app: &AppHandle) {
    let light = light_taskbar(app);
    if let Some(tray) = app.tray_by_id(TRAY_ID)
        && let Err(error) = tray.set_icon(Some(tray_icon(light)))
    {
        tracing::debug!("Could not change the tray icon: {error}");
    }
    if let Some(window) = app.get_webview_window("main")
        && let Err(error) = window.set_icon(window_icon(light))
    {
        tracing::debug!("Could not change the window icon: {error}");
    }
}

#[cfg(windows)]
fn system_uses_light_theme() -> Option<bool> {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};

    let wide = |text: &str| text.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let key = wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let name = wide("SystemUsesLightTheme");
    let mut value: u32 = 0;
    let mut bytes = std::mem::size_of::<u32>() as u32;
    // SAFETY: the strings are NUL-terminated and `value` has room for the DWORD the call is limited to.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&raw mut value).cast(),
            &mut bytes,
        )
    };
    (status == ERROR_SUCCESS).then_some(value != 0)
}

#[cfg(not(windows))]
fn system_uses_light_theme() -> Option<bool> {
    None
}
