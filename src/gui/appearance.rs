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

#[cfg(target_os = "linux")]
fn read_system_accent() -> Option<[u8; 3]> {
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
