//! Read the writer's acknowledged frame over loopback, including separate daemons.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::time::Duration;

use tauri::State;

use super::AppState;
use crate::gamesense::{DisplayControl, DisplayFrame, MonitorScreen};

fn reset_picture() -> crate::screen::ScreenBitmap {
    // Same centred wordmark as the OLED editor's Reset button.
    const ROWS: [u128; 18] = [
        0x00000000000000000000000000000000,
        0x001c00001c000000300000000c000000,
        0x001c00001c000000700000000c000000,
        0x061c00001c0000007000000000000000,
        0x067f00001c0200007000040000000000,
        0x00ff80fe7f1fc1fc71fc3f8eee3f07f0,
        0x01e3c1ff7f3fe3fe73de7bcfee7b8f78,
        0x0380e3c71c70e38f770e60ef0ee1cc38,
        0x031c63c01c7077077380e0ee0ec0ce00,
        0x1f3e71fc1cfff7ff73f0ffee0cffefc0,
        0x3f3670ff1cfff7ff71fcffee0cffe7f8,
        0x1f3e700f9cf00700701ee00e0cc00078,
        0x031ce0039c7007007006e00e0cc0001c,
        0x0380e3c39c78e387770670ee0ee0dc1c,
        0x01e3c1ff1f3fe3fe73fe7fce0e7fcff8,
        0x00ff80fe0f1fc1fc71fc3f8e0e3f07f0,
        0x007f0000000000000000000000000000,
        0x00000000000000000000000000000000,
    ];
    let mut picture = crate::screen::ScreenBitmap::new();
    for (y, row) in ROWS.iter().enumerate() {
        for x in 0..128 {
            picture.set_pixel(x, y + 11, row & (1 << (127 - x)) != 0);
        }
    }
    picture
}

/// Finish the physical write before Tauri terminates the embedded daemon.
///
/// As GG does when it shuts down (`disable_gamesense_oled`), the screen goes back to the keyboard, which shows its
/// own picture again. A keyboard that cannot take the screen back gets OpenGG's logo instead, so it is not left on
/// a stale statistic.
pub(super) fn reset_on_exit(state: &AppState) -> Result<(), String> {
    let picture = reset_picture();
    let port = state
        .config
        .lock()
        .map_err(|_| "Configuration is unavailable")?
        .gamesense
        .port;
    // A separate daemon must stop writing too, rather than take the screen again after the window exits.
    let body = serde_json::to_vec(&DisplayControl::Keyboard).map_err(|error| error.to_string())?;
    if let Err(error) = request(port, "POST", "/opengg/display/control", Some(&body)) {
        tracing::warn!("Could not hand the screen back through the daemon: {error}");
    }
    let manager = state.manager.lock().map_err(|_| "Device manager is unavailable")?;
    for info in manager.keyboards() {
        let mut keyboard = manager.open_keyboard(info).map_err(|error| error.to_string())?;
        // The keyboards the screen writer paints: the Apex Pro Gen 3, and an inherited one the user chose.
        if crate::devices::keyboards::oled::oled_painted(info.product_id) {
            // The exit event runs on the main thread, which may already drive a runtime: the write gets a
            // thread and a runtime of its own (see `blocking_now`).
            let picture = &picture;
            let keyboard = &mut keyboard;
            super::blocking::blocking_now(|| async move {
                // The screen writer holds the keyboard for a moment every second: a write that finds it busy
                // waits a little and tries again, for up to two seconds.
                let mut attempt = 0;
                let mut released = true;
                loop {
                    let result = if released {
                        crate::devices::keyboards::oled::release(keyboard.as_mut()).await
                    } else {
                        crate::devices::keyboards::oled::show(keyboard.as_mut(), picture).await
                    };
                    match result {
                        Ok(()) => return Ok(()),
                        Err(error) if attempt < 20 && error.is_busy() => {
                            attempt += 1;
                            tokio::time::sleep(Duration::from_millis(100)).await;
                        }
                        // Not known on this keyboard: the logo instead.
                        Err(_) if released => released = false,
                        Err(error) => return Err(error.to_string()),
                    }
                }
            })
            .map_err(|error| format!("Could not restore the screen of {}: {error}", info.name))?;
        }
    }
    Ok(())
}

/// Give the screens of the given inherited keyboards back, before unsafe mode goes off: the screen writer stops
/// painting them, and without this they would keep the last picture until unplugged. Runs while unsafe mode is
/// still on, so the keyboards open unwrapped. A failure is logged, not returned: unsafe mode goes off anyway.
pub(super) fn release_inherited(state: &AppState, product_ids: &[u16]) {
    if product_ids.is_empty() {
        return;
    }
    let Ok(manager) = state.manager.lock() else {
        return;
    };
    for info in manager.keyboards() {
        if !product_ids.contains(&info.product_id) {
            continue;
        }
        let Ok(mut keyboard) = manager.open_keyboard(info) else {
            continue;
        };
        let keyboard = &mut keyboard;
        let result = super::blocking::blocking_now(|| async move {
            let mut attempt = 0;
            loop {
                match crate::devices::keyboards::oled::release(keyboard.as_mut()).await {
                    Err(error) if attempt < 20 && error.is_busy() => {
                        attempt += 1;
                        tokio::time::sleep(Duration::from_millis(100)).await;
                    }
                    other => return other.map_err(|error| error.to_string()),
                }
            }
        });
        if let Err(error) = result {
            tracing::warn!("Could not give the screen back to {}: {error}", info.name);
        }
    }
}

pub(super) fn monitor_control(screen: &str) -> Result<DisplayControl, String> {
    if screen == "auto" {
        return Ok(DisplayControl::Monitor);
    }
    MonitorScreen::from_event(screen)
        .map(|event| DisplayControl::Screen { event })
        .ok_or_else(|| "Unknown OLED screen".to_string())
}

#[tauri::command]
pub(super) async fn oled_display_snapshot(state: State<'_, AppState>) -> Result<Option<DisplayFrame>, String> {
    let port = state
        .config
        .lock()
        .map_err(|_| "Configuration lock unavailable")?
        .gamesense
        .port;
    tauri::async_runtime::spawn_blocking(move || read_frame(port).map_err(|error| error.to_string()))
        .await
        .map_err(|error| error.to_string())?
}

fn read_frame(port: u16) -> std::io::Result<Option<DisplayFrame>> {
    let body = request(port, "GET", "/opengg/display", None)?;
    let frame: Option<DisplayFrame> = serde_json::from_slice(&body)?;
    if frame.as_ref().is_some_and(|frame| frame.bytes.len() != 640) {
        return Err(std::io::Error::other("Invalid display dimensions"));
    }
    Ok(frame)
}

pub(super) async fn control(port: u16, control: Option<DisplayControl>) -> Result<DisplayControl, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let body = control
            .as_ref()
            .map(serde_json::to_vec)
            .transpose()
            .map_err(|error| error.to_string())?;
        let response = request(
            port,
            if body.is_some() { "POST" } else { "GET" },
            "/opengg/display/control",
            body.as_deref(),
        )
        .map_err(|error| unavailable(&error))?;
        serde_json::from_slice(&response).map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Why the OLED cannot be driven, in words. The screen is driven by the daemon: when nothing answers on its port
/// (refused, or on Windows a timeout, which retries a closed loopback port for about two seconds), the daemon is
/// not running, as after `opengg gui`.
fn unavailable(error: &std::io::Error) -> String {
    use std::io::ErrorKind;
    match error.kind() {
        ErrorKind::ConnectionRefused | ErrorKind::TimedOut | ErrorKind::WouldBlock => {
            "The OLED is driven by the OpenGG daemon, which is not running. Start OpenGG with `opengg` (window and              daemon) or run `opengg daemon`; `opengg gui` opens the window alone."
                .to_string()
        }
        _ => format!("OLED control unavailable: {error}"),
    }
}

pub(super) fn request(port: u16, method: &str, path: &str, body: Option<&[u8]>) -> std::io::Result<Vec<u8>> {
    // An animation is a body of megabytes: each one adds a second.
    let timeout =
        Duration::from_millis(750) + Duration::from_secs(body.map_or(0, |body| body.len() as u64 / 1_000_000));
    let mut stream = TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, port)), timeout)?;
    stream.set_read_timeout(Some(timeout))?;
    stream.set_write_timeout(Some(timeout))?;
    let body = body.unwrap_or_default();
    let headers = format!(
        "{method} {path} HTTP/1.0\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\nContent-Type: application/json\r\nX-OpenGG-Display: 1\r\nContent-Length: {}\r\n\r\n",
        body.len()
    );
    stream.write_all(headers.as_bytes())?;
    stream.write_all(body)?;
    let mut response = Vec::new();
    stream.take(16_385).read_to_end(&mut response)?;
    if response.len() > 16_384 {
        return Err(std::io::Error::other("Display response too large"));
    }
    let header_end = response
        .windows(4)
        .position(|bytes| bytes == b"\r\n\r\n")
        .ok_or_else(|| std::io::Error::other("Invalid display response"))?;
    if !response.starts_with(b"HTTP/1.0 200 ") && !response.starts_with(b"HTTP/1.1 200 ") {
        return Err(std::io::Error::other(
            "Daemon rejected display request; restart it after updating",
        ));
    }
    Ok(response[header_end + 4..].to_vec())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_missing_daemon_is_named() {
        for kind in [std::io::ErrorKind::ConnectionRefused, std::io::ErrorKind::TimedOut] {
            let text = super::unavailable(&std::io::Error::from(kind));
            assert!(text.contains("daemon") && text.contains("opengg gui"), "{text}");
        }
    }

    use super::*;

    #[test]
    fn display_screen_commands_validate_all_supported_events() {
        assert!(matches!(monitor_control("auto").unwrap(), DisplayControl::Monitor));
        for screen in [
            MonitorScreen::Cpu,
            MonitorScreen::Gpu,
            MonitorScreen::Ram,
            MonitorScreen::Temperature,
        ] {
            assert!(
                matches!(monitor_control(screen.event()).unwrap(), DisplayControl::Screen { event } if event == screen)
            );
        }
        assert!(monitor_control("unknown").is_err());
    }

    fn reply(body: String) -> std::io::Result<Option<DisplayFrame>> {
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let request = read_request(&mut stream);
            assert!(request.starts_with(b"GET /opengg/display HTTP/1.0"));
            write!(
                stream,
                "HTTP/1.0 200 OK\r\nContent-Length: {}\r\n\r\n{}",
                body.len(),
                body
            )
            .unwrap();
        });
        let frame = read_frame(port);
        server.join().unwrap();
        frame
    }

    fn read_request(stream: &mut TcpStream) -> Vec<u8> {
        let mut request = Vec::new();
        let mut byte = [0; 1];
        while !request.ends_with(b"\r\n\r\n") {
            stream.read_exact(&mut byte).unwrap();
            request.push(byte[0]);
            assert!(request.len() < 4096);
        }
        request
    }

    #[test]
    fn display_control_transport_sends_native_header_and_complete_image() {
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let body = serde_json::to_vec(&DisplayControl::Image { bytes: vec![0x81; 640] }).unwrap();
        let expected = body.clone();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let headers = read_request(&mut stream);
            let headers = String::from_utf8(headers).unwrap();
            assert!(headers.starts_with("POST /opengg/display/control HTTP/1.0"));
            assert!(headers.contains("X-OpenGG-Display: 1\r\n"));
            assert!(headers.contains(&format!("Content-Length: {}\r\n", expected.len())));
            let mut received = vec![0; expected.len()];
            stream.read_exact(&mut received).unwrap();
            assert_eq!(received, expected);
            write!(stream, "HTTP/1.0 200 OK\r\nContent-Length: {}\r\n\r\n", received.len()).unwrap();
            stream.write_all(&received).unwrap();
        });
        let response = request(port, "POST", "/opengg/display/control", Some(&body)).unwrap();
        server.join().unwrap();
        let control: DisplayControl = serde_json::from_slice(&response).unwrap();
        assert_eq!(control.picture().unwrap().data().as_slice(), vec![0x81; 640]);
    }

    #[test]
    fn reads_frames_from_a_separate_process_transport_and_handles_no_writer() {
        assert!(reply("null".to_string()).unwrap().is_none());
        let frame = DisplayFrame {
            bytes: vec![0x81; 640],
            icon: Some(27),
            device: "Test".to_string(),
            written_at_ms: 42,
            max_age_ms: 5000,
        };
        let received = reply(serde_json::to_string(&frame).unwrap()).unwrap().unwrap();
        assert_eq!(received.bytes, frame.bytes);
        assert_eq!(received.written_at_ms, 42);
    }

    #[test]
    fn refuses_invalid_bitmaps() {
        let frame = DisplayFrame {
            bytes: vec![0; 639],
            icon: None,
            device: "Test".to_string(),
            written_at_ms: 0,
            max_age_ms: 5000,
        };
        assert!(reply(serde_json::to_string(&frame).unwrap()).is_err());
    }
}
