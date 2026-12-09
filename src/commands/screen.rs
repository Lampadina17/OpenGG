use std::time::Duration;

use opengg::screen::{ScreenEvent, png};
use opengg::stats::{StatsCollector, SystemStats};
use opengg::{Error, Result};

use crate::cli::ScreenAction;

/// Show the system statistics on the screen of a device.
pub(crate) async fn cmd_screen(action: ScreenAction) -> Result<()> {
    match action {
        ScreenAction::Preview { png: png_path, event } => {
            let stats = collect().await?;
            let events = events_of(&stats, event.as_deref());

            for event in &events {
                let bitmap = event.render();
                println!("{}", event.summary());
                print!("{}", bitmap.to_ascii_art());

                if let Some(path) = &png_path {
                    let bytes = png::write_png(&bitmap).map_err(Error::Other)?;
                    std::fs::write(path, bytes)?;
                    println!("wrote {}", path);
                }
            }
        }
        ScreenAction::Raw { bytes, with_picture } => {
            let codes: Vec<u8> = bytes
                .split(',')
                .filter_map(|part| u8::from_str_radix(part.trim(), 16).ok())
                .collect();
            // Reports go out as built, so these bytes are real commands: the ones that change what the board runs
            // or keeps (APPLY, profile and flash commands) are refused, as in `opengg fuzz`.
            if let Some(code) = codes
                .iter()
                .find(|code| opengg::devices::fuzz::NEVER_FUZZED.contains(code))
            {
                return Err(opengg::Error::InvalidConfig(format!(
                    "0x{code:02X} changes what the keyboard runs or stores: `screen raw` does not send it"
                )));
            }

            let manager = crate::new_device_manager()?;
            let keyboards = manager.keyboards();
            let bitmap = opengg::screen::test_pattern();
            for info in keyboards {
                let mut keyboard = manager.open_keyboard(info)?;
                if !keyboard.has_screen() {
                    continue;
                }
                if with_picture {
                    keyboard.write_screen(&bitmap, 1).await?;
                }
                for code in &codes {
                    keyboard.write_raw_command(*code).await?;
                }
                println!("sent {codes:?} -> {}", info.name);
            }
        }
        ScreenAction::PatternFilled { device } => {
            let manager = crate::new_device_manager()?;
            let keyboards = manager.keyboards();
            let bitmap = opengg::screen::test_pattern_filled_top();
            let mut written = 0usize;
            for info in keyboards {
                if let Some(wanted) = &device
                    && info.product_id != *wanted
                {
                    continue;
                }
                let mut keyboard = manager.open_keyboard(info)?;
                if !keyboard.has_screen() {
                    continue;
                }
                keyboard.write_screen(&bitmap, 1).await?;
                println!("filled test pattern -> {}", info.name);
                written += 1;
            }
            if written == 0 {
                return Err(Error::DeviceNotFound(
                    "no keyboard with a screen took the picture".to_string(),
                ));
            }
        }
        ScreenAction::Pattern { device } => {
            let manager = crate::new_device_manager()?;
            let keyboards = manager.keyboards();
            if keyboards.is_empty() {
                return Err(Error::DeviceNotFound("no SteelSeries keyboard found".to_string()));
            }

            let bitmap = opengg::screen::test_pattern();
            let mut written = 0usize;
            for info in keyboards {
                if let Some(wanted) = &device
                    && info.product_id != *wanted
                {
                    continue;
                }
                let mut keyboard = manager.open_keyboard(info)?;
                if !keyboard.has_screen() {
                    continue;
                }
                keyboard.write_screen(&bitmap, 1).await?;
                println!("test pattern → {}", info.name);
                written += 1;
            }

            if written == 0 {
                return Err(Error::DeviceNotFound(
                    "no keyboard with a screen took the picture".to_string(),
                ));
            }
        }
        ScreenAction::Show { event, device } => {
            let stats = collect().await?;
            let events = events_of(&stats, Some(event.as_str()));
            if events.is_empty() {
                return Err(Error::Other(format!("no event named {event:?} to draw")));
            }

            let manager = crate::new_device_manager()?;
            let keyboards = manager.keyboards();
            if keyboards.is_empty() {
                return Err(Error::DeviceNotFound("no SteelSeries keyboard found".to_string()));
            }

            let mut written = 0usize;
            for info in keyboards {
                if let Some(wanted) = &device
                    && info.product_id != *wanted
                {
                    continue;
                }

                let mut keyboard = manager.open_keyboard(info)?;
                // `0x61` is GG's screener on the GameSense OLED family only; on the wireless TKLs it is the
                // lighting frame.
                if opengg::devices::keyboards::oled::oled_family(info.product_id)
                    != Some(opengg::devices::keyboards::oled::OledFamily::GameSense)
                    || !keyboard.has_screen()
                {
                    continue;
                }
                for event in &events {
                    // The picture of the screener goes out with the command
                    // `0x61` and takes the whole panel; it belongs to no
                    // profile slot. A failure is reported as it is: the
                    // statistics never fall back to the picture of a profile,
                    // which would touch a slot and hide the first line under
                    // the status bar the board paints itself.
                    let bitmap = event.render();
                    keyboard.write_screen_gamesense(&bitmap).await?;
                    println!("{} → {}", event.summary(), info.name);
                    written += 1;
                }
            }

            if written == 0 {
                return Err(Error::DeviceNotFound(
                    "no keyboard with a screen took the picture".to_string(),
                ));
            }
        }
    }

    Ok(())
}

/// Take a sample of the machine.
async fn collect() -> Result<SystemStats> {
    let collector = std::sync::Arc::new(parking_lot::Mutex::new(StatsCollector::new()));

    // The CPU load is a delta between two samples: give sysinfo its window.
    tokio::time::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL + Duration::from_millis(50)).await;

    let worker = collector.clone();
    tokio::task::spawn_blocking(move || worker.lock().snapshot())
        .await
        .map_err(|e| Error::Other(format!("System stats collection failed: {e}")))
}

/// The screen events of a sample: the four of GG, or the one asked for.
fn events_of(stats: &SystemStats, event: Option<&str>) -> Vec<ScreenEvent> {
    // The lines are the ones of the binding of the event: the percentage and
    // the data, or the two temperatures. The icon names the event.
    let all: Vec<ScreenEvent> = stats
        .events()
        .into_iter()
        .map(|event| {
            let take = |key: &str| {
                event
                    .frame
                    .iter()
                    .find(|(name, _)| name == key)
                    .map(|(_, text)| text.clone())
            };
            let lines = match event.event {
                opengg::stats::EVENT_TEMP => {
                    vec![take("celsiusCPU"), take("celsiusGPU")]
                }
                _ => vec![take("percent"), take("data")],
            };
            ScreenEvent {
                icon_id: icon_of(event.event),
                lines: lines.into_iter().flatten().collect(),
            }
        })
        .collect();

    match event {
        None => all,
        Some(wanted) => {
            let wanted = wanted.to_ascii_lowercase();
            all.into_iter()
                .filter(|event| match event.icon_id {
                    Some(icon::CPU) => wanted == "cpu",
                    Some(icon::GPU) => wanted == "gpu",
                    Some(icon::RAM) => wanted == "ram",
                    Some(icon::TEMP) => wanted == "temp" || wanted == "temperature",
                    _ => false,
                })
                .collect()
        }
    }
}

/// The icon ids of the four system stats events.
mod icon {
    pub const CPU: u8 = 27;
    pub const GPU: u8 = 28;
    pub const RAM: u8 = 29;
    pub const TEMP: u8 = 43;
}

/// The icon id of a system stats event.
fn icon_of(event: &str) -> Option<u8> {
    match event {
        opengg::stats::EVENT_CPU => Some(icon::CPU),
        opengg::stats::EVENT_GPU => Some(icon::GPU),
        opengg::stats::EVENT_RAM => Some(icon::RAM),
        opengg::stats::EVENT_TEMP => Some(icon::TEMP),
        _ => None,
    }
}
