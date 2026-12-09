//! Read the desktop accent without modifying system settings.

#[tauri::command]
pub(super) async fn system_accent() -> Option<[u8; 3]> {
    tauri::async_runtime::spawn_blocking(read_system_accent)
        .await
        .ok()
        .flatten()
}

#[cfg(target_os = "windows")]
pub(super) fn read_system_accent() -> Option<[u8; 3]> {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};

    let key: Vec<u16> = r"Software\Microsoft\Windows\DWM".encode_utf16().chain([0]).collect();
    let name: Vec<u16> = "AccentColor".encode_utf16().chain([0]).collect();
    let mut color = 0u32;
    let mut size = std::mem::size_of::<u32>() as u32;
    // SAFETY: strings are NUL-terminated, color is a writable DWORD, and
    // the type filter rejects non-DWORD values. Only HKCU is read.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&mut color as *mut u32).cast(),
            &mut size,
        )
    };
    if status != ERROR_SUCCESS || size != 4 {
        return None;
    }
    // DWM stores AccentColor as ABGR (red is the low byte).
    Some([color as u8, (color >> 8) as u8, (color >> 16) as u8])
}

/// The desktop's accent: the freedesktop portal (GNOME 47 and later, KDE), else the colour the GTK theme is named
/// after (GNOME 46 has no accent setting: Ubuntu 24.04 picks a `Yaru-<colour>` theme instead).
#[cfg(target_os = "linux")]
pub(super) fn read_system_accent() -> Option<[u8; 3]> {
    portal_accent().or_else(theme_accent)
}

/// The accent of the GTK theme, from its name (`Yaru-blue-dark`, `Fluent-grey-Dark`, `Orchis-Purple`).
#[cfg(target_os = "linux")]
fn theme_accent() -> Option<[u8; 3]> {
    use gio::prelude::*;

    const SCHEMA: &str = "org.gnome.desktop.interface";
    // `Settings::new` aborts on a missing schema: look it up first.
    gio::SettingsSchemaSource::default()?.lookup(SCHEMA, true)?;
    let theme = gio::Settings::new(SCHEMA).string("gtk-theme");
    accent_of_theme(theme.as_str())
}

/// The accent a GTK theme is named after. Yaru's colours are Ubuntu's; the others are the usual Material shades
/// the Fluent, Orchis and Colloid themes use.
#[cfg(any(target_os = "linux", test))]
fn accent_of_theme(theme: &str) -> Option<[u8; 3]> {
    let theme = theme.to_ascii_lowercase();
    let mut words = theme.split(['-', '_', ' ']);
    let family = words.next()?;
    let words: Vec<&str> = words.collect();
    let colour = |name: &str| words.contains(&name);
    let named = [
        ("bark", [0x78, 0x78, 0x59]),
        ("sage", [0x65, 0x7b, 0x69]),
        ("olive", [0x4b, 0x85, 0x01]),
        ("viridian", [0x03, 0x87, 0x5b]),
        ("prussiangreen", [0x30, 0x82, 0x80]),
        ("blue", [0x00, 0x73, 0xe5]),
        ("purple", [0x77, 0x64, 0xd8]),
        ("magenta", [0xb3, 0x4c, 0xb3]),
        ("red", [0xda, 0x34, 0x50]),
        ("pink", [0xec, 0x40, 0x7a]),
        ("orange", [0xe9, 0x54, 0x20]),
        ("yellow", [0xfb, 0xc0, 0x2d]),
        ("green", [0x4c, 0xaf, 0x50]),
        ("teal", [0x00, 0x96, 0x88]),
        ("grey", [0x9e, 0x9e, 0x9e]),
        ("gray", [0x9e, 0x9e, 0x9e]),
    ];
    if let Some((_, rgb)) = named.iter().find(|(name, _)| colour(name)) {
        return Some(*rgb);
    }
    // Plain Yaru is Ubuntu's orange.
    (family == "yaru").then_some([0xe9, 0x54, 0x20])
}

#[cfg(target_os = "linux")]
fn portal_accent() -> Option<[u8; 3]> {
    use gio::glib::variant::ToVariant;

    let bus = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).ok()?;
    // Read has an extra variant wrapper, but is supported by older portals too.
    let reply = bus
        .call_sync(
            Some("org.freedesktop.portal.Desktop"),
            "/org/freedesktop/portal/desktop",
            "org.freedesktop.portal.Settings",
            "Read",
            Some(&("org.freedesktop.appearance", "accent-color").to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            1500,
            gio::Cancellable::NONE,
        )
        .ok()?;
    let value = reply.try_child_value(0)?.as_variant()?.as_variant()?;
    let (r, g, b) = value.get::<(f64, f64, f64)>()?;
    channels_to_rgb([r, g, b])
}

#[cfg(target_os = "macos")]
fn read_system_accent() -> Option<[u8; 3]> {
    use objc2_app_kit::{NSColor, NSColorSpace};

    let color = NSColor::controlAccentColor().colorUsingColorSpace(&NSColorSpace::sRGBColorSpace())?;
    channels_to_rgb([color.redComponent(), color.greenComponent(), color.blueComponent()])
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn channels_to_rgb(channels: [f64; 3]) -> Option<[u8; 3]> {
    if !channels.iter().all(|value| (0.0..=1.0).contains(value)) {
        return None;
    }
    Some(channels.map(|value| (value * 255.0).round() as u8))
}

#[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
fn read_system_accent() -> Option<[u8; 3]> {
    None
}

#[cfg(test)]
mod tests {
    use super::accent_of_theme;

    #[test]
    fn the_accent_comes_from_the_colour_in_the_theme_name() {
        assert_eq!(accent_of_theme("Fluent-grey-Dark"), Some([0x9e, 0x9e, 0x9e]));
        assert_eq!(accent_of_theme("Yaru-blue-dark"), Some([0x00, 0x73, 0xe5]));
        assert_eq!(accent_of_theme("Yaru-prussiangreen"), Some([0x30, 0x82, 0x80]));
        assert_eq!(accent_of_theme("Yaru-dark"), Some([0xe9, 0x54, 0x20]));
        assert_eq!(accent_of_theme("Orchis-Purple-Dark"), Some([0x77, 0x64, 0xd8]));
        assert_eq!(accent_of_theme("Adwaita-dark"), None);
        // A colour word inside the family name is not an accent.
        assert_eq!(accent_of_theme("Redmond"), None);
    }
}
