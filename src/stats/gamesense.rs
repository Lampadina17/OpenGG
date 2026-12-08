//! GameSense producer for the system stats.
//!
//! GG's System Monitor engine app registers a `STATS` pseudo game and pushes
//! the four `UPDATE-*-STATS` events; the engine binds them to the device
//! screens. The producer below does the same inside opengg, so a game or an
//! overlay can bind the same events on the local GameSense server.

use std::collections::HashMap;

use serde_json::Value;

use crate::gamesense::{EventBinding, EventData, GameEvent, GameMetadata, GameSenseServer, Handler, ScreenData};

use super::{
    EVENT_CPU, EVENT_GPU, EVENT_RAM, EVENT_TEMP, STATS_GAME, STATS_GAME_DISPLAY_NAME, StatsEvent, SystemStats,
};
use crate::screen::ScreenEvent;

/// Icon ids the GG bindings use for the four events.
const ICON_CPU: u8 = 27;
const ICON_GPU: u8 = 28;
const ICON_RAM: u8 = 29;
const ICON_TEMP: u8 = 43;

const SCREEN_BINDINGS: [(&str, u8, &[&str]); 4] = [
    (EVENT_CPU, ICON_CPU, &["percent", "data"]),
    (EVENT_GPU, ICON_GPU, &["percent", "data"]),
    (EVENT_RAM, ICON_RAM, &["percent", "data"]),
    (EVENT_TEMP, ICON_TEMP, &["celsiusCPU", "celsiusGPU"]),
];

/// Renderable screen data without a running server, GG installation or device.
pub fn screen_event(event: &StatsEvent) -> Option<ScreenEvent> {
    let (_, icon, keys) = SCREEN_BINDINGS.iter().find(|(name, _, _)| *name == event.event)?;
    Some(ScreenEvent {
        icon_id: Some(*icon),
        lines: keys
            .iter()
            .map(|key| {
                event
                    .frame
                    .iter()
                    .find(|(name, _)| name.as_str() == *key)
                    .map(|(_, value)| value.clone())
                    .unwrap_or_default()
            })
            .collect(),
    })
}

/// Register the `STATS` game and its events on the server.
pub fn register(server: &GameSenseServer) {
    server.register_local_game(GameMetadata {
        game: STATS_GAME.to_string(),
        game_display_name: STATS_GAME_DISPLAY_NAME.to_string(),
        developer: "SteelSeries".to_string(),
        deinitialize_timer_length_ms: None,
    });

    for (event, icon, lines) in SCREEN_BINDINGS {
        server.bind_local_event(EventBinding {
            game: STATS_GAME.to_string(),
            event: event.to_string(),
            min_value: 0,
            max_value: 100,
            icon_id: Some(icon),
            handlers: vec![Handler::Screen {
                zone: "one".to_string(),
                datas: Some(
                    lines
                        .iter()
                        .enumerate()
                        .map(|(index, key)| ScreenData {
                            line: index as u8,
                            text: None,
                            context_frame_key: Some((*key).to_string()),
                            icon_id: Some(icon),
                            has_progress_bar: None,
                        })
                        .collect(),
                ),
            }],
        });
    }
}

/// Emit the events of a sample.
pub fn emit(server: &GameSenseServer, stats: &SystemStats) {
    for event in stats.events() {
        server.emit_local_event(&to_game_event(&event));
    }
}

/// Turn a sample event into the GameSense event the server expects.
fn to_game_event(event: &StatsEvent) -> GameEvent {
    let frame: HashMap<String, Value> = event
        .frame
        .iter()
        .map(|(key, text)| (key.clone(), Value::String(text.clone())))
        .collect();

    GameEvent {
        game: STATS_GAME.to_string(),
        event: event.event.to_string(),
        data: EventData {
            value: event.value,
            frame: Some(frame),
        },
    }
}
