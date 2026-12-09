//! GameSense HTTP server implementation.

use axum::{
    Json, Router,
    extract::State,
    http::{HeaderMap, HeaderValue, Method, StatusCode, header},
    routing::{get, post},
};
use parking_lot::RwLock;
use std::collections::HashMap;
#[cfg(unix)]
use std::fs;
use std::net::SocketAddr;
#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::sync::Arc;
use tower_http::cors::{AllowOrigin, CorsLayer};
use tracing::{debug, info};

use super::*;
use crate::{Error, Result};

/// Type alias for RGB callback functions.
type RgbCallback = Box<dyn Fn(&str, u8, u8, u8) + Send + Sync>;

/// Type alias for the screen callback: it gets the event of a `screened` handler.
type ScreenCallback = Box<dyn Fn(&crate::screen::ScreenEvent) + Send + Sync>;

/// Last frame successfully sent to the supported physical OLED, not a read-back.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct DisplayFrame {
    pub bytes: Vec<u8>,
    pub icon: Option<u8>,
    pub device: String,
    pub written_at_ms: u64,
    pub max_age_ms: u64,
}

/// Live display ownership. Images use the existing screen writer, not profile deployment.
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
pub enum DisplayControl {
    #[default]
    Monitor,
    Screen {
        event: MonitorScreen,
    },
    Image {
        bytes: Vec<u8>,
    },
    /// The keyboard shows its own screen: OpenGG writes no frame and gives the screen back once.
    Keyboard,
    /// An animation: pictures of 640 bytes each (as [`DisplayControl::Image`]), shown one after the other every
    /// [`ANIMATION_STEP`] and again from the first, as GG plays an animated GIF on the screen.
    Animation {
        frames: Vec<Vec<u8>>,
    },
}

/// How long each picture of an animation stays on the screen: GG's `ANIMATION_FRAMERATE` (100 ms) and the
/// `sequence-step-length-ms` of its keyboard specification.
pub const ANIMATION_STEP: std::time::Duration = std::time::Duration::from_millis(100);

/// The most pictures an animation holds: GG's `MAX_FRAMES_ALLOWED`.
pub const ANIMATION_MAX_FRAMES: usize = 600;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum MonitorScreen {
    #[serde(rename = "UPDATE-CPU-STATS")]
    Cpu,
    #[serde(rename = "UPDATE-GPU-STATS")]
    Gpu,
    #[serde(rename = "UPDATE-RAM-STATS")]
    Ram,
    #[serde(rename = "UPDATE-TEMP-STATS")]
    Temperature,
}

impl MonitorScreen {
    pub fn from_event(event: &str) -> Option<Self> {
        match event {
            crate::stats::EVENT_CPU => Some(Self::Cpu),
            crate::stats::EVENT_GPU => Some(Self::Gpu),
            crate::stats::EVENT_RAM => Some(Self::Ram),
            crate::stats::EVENT_TEMP => Some(Self::Temperature),
            _ => None,
        }
    }

    pub fn event(self) -> &'static str {
        match self {
            Self::Cpu => crate::stats::EVENT_CPU,
            Self::Gpu => crate::stats::EVENT_GPU,
            Self::Ram => crate::stats::EVENT_RAM,
            Self::Temperature => crate::stats::EVENT_TEMP,
        }
    }

    pub fn icon(self) -> u8 {
        match self {
            Self::Cpu => crate::screen::ICON_ID_CPU,
            Self::Gpu => crate::screen::ICON_ID_GPU,
            Self::Ram => crate::screen::ICON_ID_RAM,
            Self::Temperature => crate::screen::ICON_ID_TEMP,
        }
    }
}

impl DisplayControl {
    /// What the screen shows when OpenGG starts: the user's last choice, as `[stats]` keeps it. An Image without a
    /// picture, or an unknown statistic, starts on Monitor's cycle.
    pub fn from_saved(stats: &crate::config::StatsConfig) -> Self {
        match stats.screen_mode {
            crate::config::ScreenMode::Off => Self::Keyboard,
            crate::config::ScreenMode::Image if stats.screen_animated => crate::config::load_screen_animation()
                .filter(|frames| frames.len() <= ANIMATION_MAX_FRAMES)
                .map_or(Self::Monitor, |frames| Self::Animation { frames }),
            crate::config::ScreenMode::Image => stats
                .screen_image
                .as_deref()
                .and_then(crate::config::decode_screen_image)
                .map_or(Self::Monitor, |bytes| Self::Image { bytes }),
            crate::config::ScreenMode::Monitor => {
                MonitorScreen::from_event(&stats.screen_event).map_or(Self::Monitor, |event| Self::Screen { event })
            }
        }
    }

    /// A pinned screen never falls back to a different statistic, even without sensor data.
    pub fn pinned_picture(
        &self,
        pictures: &HashMap<u8, crate::screen::ScreenBitmap>,
    ) -> Option<(u8, crate::screen::ScreenBitmap)> {
        let Self::Screen { event } = self else {
            return None;
        };
        let icon = event.icon();
        let picture = pictures.get(&icon).cloned().unwrap_or_else(|| {
            crate::screen::ScreenEvent {
                icon_id: Some(icon),
                lines: if *event == MonitorScreen::Temperature {
                    vec!["CPU: N/A".to_string(), "GPU: N/A".to_string()]
                } else {
                    vec!["N/A".to_string()]
                },
            }
            .render()
        });
        Some((icon, picture))
    }

    pub fn picture(&self) -> Option<crate::screen::ScreenBitmap> {
        let Self::Image { bytes } = self else {
            return None;
        };
        Some(bitmap_of(bytes))
    }

    /// The control as the endpoint answers it: an animation without its pictures, which are megabytes the client
    /// already has (the window's client reads at most 16 KiB of an answer).
    fn answer(&self) -> Self {
        match self {
            Self::Animation { .. } => Self::Animation { frames: Vec::new() },
            other => other.clone(),
        }
    }

    /// The picture of an animation that is on the screen `elapsed` after it started; `None` when this is no
    /// animation.
    pub fn frame_at(&self, elapsed: std::time::Duration) -> Option<(usize, crate::screen::ScreenBitmap)> {
        let Self::Animation { frames } = self else {
            return None;
        };
        if frames.is_empty() {
            return None;
        }
        let index = (elapsed.as_millis() / ANIMATION_STEP.as_millis()) as usize % frames.len();
        Some((index, bitmap_of(&frames[index])))
    }
}

/// A picture of 640 bytes, row by row, the first pixel in the high bit.
fn bitmap_of(bytes: &[u8]) -> crate::screen::ScreenBitmap {
    let mut picture = crate::screen::ScreenBitmap::new();
    for (index, byte) in bytes.iter().take(crate::screen::SCREEN_BYTES).enumerate() {
        for bit in 0..8 {
            let pixel = index * 8 + bit;
            picture.set_pixel(
                pixel % crate::screen::SCREEN_WIDTH,
                pixel / crate::screen::SCREEN_WIDTH,
                byte & (0x80 >> bit) != 0,
            );
        }
    }
    picture
}

/// Shared server state.
struct ServerState {
    /// Registered games - pre-allocate capacity for typical usage
    games: HashMap<Arc<String>, GameMetadata>,

    /// Event bindings per game - use nested HashMap with better initial capacity
    bindings: HashMap<Arc<String>, HashMap<Arc<String>, EventBinding>>,

    /// Last event values - optimize for frequent access
    event_values: HashMap<Arc<String>, HashMap<Arc<String>, i32>>,

    /// Callback for RGB updates.
    rgb_callback: Option<RgbCallback>,

    /// Callback for screen updates.
    screen_callback: Option<ScreenCallback>,
    display_frame: Option<DisplayFrame>,
    display_control: DisplayControl,
    /// When the display control last changed: an animation plays from its first picture from then.
    display_since: std::time::Instant,
    display_changed: Arc<tokio::sync::Notify>,
    /// The daemon's lighting loop: what a window of its own sends to `/opengg/lighting`.
    lighting: Option<tokio::sync::mpsc::UnboundedSender<crate::device_state::Lighting>>,
}

impl Default for ServerState {
    fn default() -> Self {
        Self {
            // Pre-allocate reasonable capacity for typical gaming scenarios
            games: HashMap::with_capacity(8),
            bindings: HashMap::with_capacity(8),
            event_values: HashMap::with_capacity(8),
            rgb_callback: None,
            screen_callback: None,
            display_frame: None,
            display_control: DisplayControl::default(),
            display_since: std::time::Instant::now(),
            display_changed: Arc::new(tokio::sync::Notify::new()),
            lighting: None,
        }
    }
}

/// GameSense-compatible HTTP server.
pub struct GameSenseServer {
    state: Arc<RwLock<ServerState>>,
    bind_addr: SocketAddr,
}

impl GameSenseServer {
    pub fn display_control(&self) -> DisplayControl {
        self.state.read().display_control.clone()
    }

    /// The picture of the animation on the screen now, and how long until the next one; `None` when the screen
    /// plays no animation. The pictures are counted from when the animation was set, on [`ANIMATION_STEP`]
    /// boundaries, so a slow write skips a picture rather than slowing the animation down.
    pub fn animation_frame(&self) -> Option<(crate::screen::ScreenBitmap, std::time::Duration)> {
        let state = self.state.read();
        let elapsed = state.display_since.elapsed();
        let (_, frame) = state.display_control.frame_at(elapsed)?;
        let step = ANIMATION_STEP.as_nanos();
        let wait = std::time::Duration::from_nanos((step - elapsed.as_nanos() % step) as u64);
        Some((frame, wait))
    }

    pub async fn display_changed(&self) {
        let changed = self.state.read().display_changed.clone();
        changed.notified().await;
    }

    /// Set what the screen shows, as the window's request does: the screen writer acts on it at once.
    pub fn set_display_control(&self, control: DisplayControl) {
        let mut state = self.state.write();
        state.display_control = control;
        state.display_since = std::time::Instant::now();
        state.display_frame = None;
        state.display_changed.notify_one();
    }

    /// Take the lighting requests of a window over the loopback port, into the daemon's lighting loop.
    pub fn set_lighting(&self, lighting: tokio::sync::mpsc::UnboundedSender<crate::device_state::Lighting>) {
        self.state.write().lighting = Some(lighting);
    }

    pub fn record_display_frame(&self, frame: DisplayFrame) {
        self.state.write().display_frame = Some(frame);
    }

    pub fn new(host: &str, port: u16) -> Result<Self> {
        let addr: SocketAddr = format!("{}:{}", host, port)
            .parse()
            .map_err(|e| Error::GameSense(format!("Invalid bind address: {}", e)))?;

        Ok(Self {
            state: Arc::new(RwLock::new(ServerState::default())),
            bind_addr: addr,
        })
    }

    /// Set a callback for RGB color changes.
    pub async fn set_rgb_callback<F>(&self, callback: F)
    where
        F: Fn(&str, u8, u8, u8) + Send + Sync + 'static,
    {
        let mut state = self.state.write();
        state.rgb_callback = Some(Box::new(callback));
    }

    /// Set a callback for screen updates.
    ///
    /// The callback gets the event of a `screened` handler: the icon of the binding and the lines of
    /// text, resolved from the frame of the event.
    pub fn set_screen_callback<F>(&self, callback: F)
    where
        F: Fn(&crate::screen::ScreenEvent) + Send + Sync + 'static,
    {
        let mut state = self.state.write();
        state.screen_callback = Some(Box::new(callback));
    }

    /// Register a game that no external SDK drives, such as the system stats
    /// producer.
    pub fn register_local_game(&self, metadata: GameMetadata) {
        let mut state = self.state.write();

        info!(
            "Registering local game: {} ({})",
            metadata.game_display_name, metadata.game
        );

        state.games.insert(Arc::new(metadata.game.clone()), metadata);
    }

    /// Bind a locally produced event to its handlers.
    pub fn bind_local_event(&self, binding: EventBinding) {
        let mut state = self.state.write();

        debug!("Binding local event: {}:{}", binding.game, binding.event);

        let game_key = state
            .bindings
            .get_key_value(&binding.game)
            .map(|(k, _)| Arc::clone(k))
            .or_else(|| state.games.get_key_value(&binding.game).map(|(k, _)| Arc::clone(k)))
            .unwrap_or_else(|| Arc::new(binding.game.clone()));

        let game_bindings = state.bindings.entry(game_key).or_default();

        let event_key = game_bindings
            .get_key_value(&binding.event)
            .map(|(k, _)| Arc::clone(k))
            .unwrap_or_else(|| Arc::new(binding.event.clone()));

        game_bindings.insert(event_key, binding);
    }

    /// Push a locally produced event through the same path as an HTTP event.
    pub fn emit_local_event(&self, event: &GameEvent) {
        debug!("Local event: {}:{} = {}", event.game, event.event, event.data.value);

        dispatch_event(&self.state, event);
    }

    /// Build the router.
    fn router(&self) -> Router {
        let state = self.state.clone();

        Router::new()
            // GameSense SDK endpoints
            .route("/game_metadata", post(register_game))
            .route("/bind_game_event", post(bind_event))
            .route("/register_game_event", post(bind_event))
            .route("/game_event", post(game_event))
            .route("/game_heartbeat", post(heartbeat))
            .route("/remove_game", post(remove_game))
            .route("/remove_game_event", post(remove_event))
            // Info endpoint
            .route("/", get(server_info))
            .route("/opengg/display", get(display_frame))
            .route(
                "/opengg/display/control",
                get(display_control)
                    .post(set_display_control)
                    // An animation of GG's 600 pictures is a few megabytes of JSON.
                    .layer(axum::extract::DefaultBodyLimit::max(16 * 1024 * 1024)),
            )
            .route("/opengg/lighting", get(lighting_info).post(lighting_request))
            .layer(
                CorsLayer::new()
                    .allow_methods([Method::GET, Method::POST, Method::OPTIONS])
                    .allow_headers([header::CONTENT_TYPE])
                    .allow_origin(AllowOrigin::predicate(|origin: &HeaderValue, _parts: &_| {
                        is_origin_allowed(origin)
                    })),
            )
            .with_state(state)
    }

    /// Start the server.
    pub async fn run(&self) -> Result<()> {
        let router = self.router();

        info!("GameSense server listening on {}", self.bind_addr);

        // Write the coreProps.json file for game discovery
        self.write_core_props().await?;

        let listener = tokio::net::TcpListener::bind(self.bind_addr).await?;
        axum::serve(listener, router).await?;

        Ok(())
    }

    /// Write coreProps.json for game SDK discovery.
    async fn write_core_props(&self) -> Result<()> {
        let props = serde_json::json!({
            "address": format!("127.0.0.1:{}", self.bind_addr.port())
        });

        // Standard location for SteelSeries Engine
        #[cfg(target_os = "linux")]
        let path = std::path::PathBuf::from("/tmp/steelseries-engine/coreProps.json");

        #[cfg(target_os = "windows")]
        let path = {
            let programdata = std::env::var("PROGRAMDATA").unwrap_or_default();
            std::path::PathBuf::from(programdata)
                .join("SteelSeries")
                .join("SteelSeries Engine 3")
                .join("coreProps.json")
        };

        #[cfg(target_os = "macos")]
        let path = std::path::PathBuf::from("/Library/Application Support/SteelSeries Engine 3/coreProps.json");

        Self::write_secure_json(&path, &props)
    }

    /// Securely write JSON content to a file, ensuring correct permissions and ownership.
    fn write_secure_json(path: &std::path::Path, content: &serde_json::Value) -> Result<()> {
        #[cfg(unix)]
        {
            // Secure directory creation for /tmp usage
            if let Some(parent) = path.parent() {
                if parent.exists() {
                    let metadata = fs::symlink_metadata(parent)?;

                    // Verify it is a directory and not a symlink
                    if !metadata.is_dir() {
                        return Err(Error::GameSense(format!(
                            "Security error: {:?} is not a directory",
                            parent
                        )));
                    }

                    // Verify ownership (must be owned by us)
                    if metadata.uid() != rustix::process::getuid().as_raw() {
                        return Err(Error::GameSense(format!(
                            "Security error: {:?} is not owned by the current user",
                            parent
                        )));
                    }
                } else {
                    // Create with strict permissions (rwx------)
                    fs::DirBuilder::new().recursive(true).mode(0o700).create(parent)?;
                }
            }

            // Secure file write
            let mut options = fs::OpenOptions::new();
            options.write(true).create(true).truncate(true);

            // Set file creation mode to 600 (rw-------)
            options.mode(0o600);

            // Do not follow symlinks for the file itself
            options.custom_flags(libc::O_NOFOLLOW);

            let file = options.open(path)?;

            // Ensure file permissions are 600 (rw-------) even if file already existed
            let mut perms = file.metadata()?.permissions();
            perms.set_mode(0o600);
            file.set_permissions(perms)?;

            // Write content
            serde_json::to_writer_pretty(file, content)?;
            debug!("Wrote secure JSON to {:?}", path);
        }

        #[cfg(not(unix))]
        {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }

            // Fallback for non-unix platforms
            let json = serde_json::to_string_pretty(content)?;
            crate::fs_utils::secure_write(path, json.as_bytes())?;

            debug!("Wrote JSON to {:?}", path);
        }

        Ok(())
    }

    /// Get the server address.
    pub fn address(&self) -> SocketAddr {
        self.bind_addr
    }
}

async fn display_frame(State(state): State<Arc<RwLock<ServerState>>>) -> Json<Option<DisplayFrame>> {
    Json(state.read().display_frame.clone())
}

async fn display_control(State(state): State<AppState>) -> Json<DisplayControl> {
    Json(state.read().display_control.answer())
}

async fn set_display_control(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(control): Json<DisplayControl>,
) -> std::result::Result<Json<DisplayControl>, StatusCode> {
    // Native loopback client only. The custom header is not permitted by CORS;
    // reject browser origins even if a client skips the preflight.
    if headers.contains_key(header::ORIGIN)
        || headers.get("x-opengg-display").and_then(|value| value.to_str().ok()) != Some("1")
    {
        return Err(StatusCode::FORBIDDEN);
    }
    if let DisplayControl::Image { bytes } = &control
        && bytes.len() != crate::screen::SCREEN_BYTES
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    if let DisplayControl::Animation { frames } = &control
        && (frames.is_empty()
            || frames.len() > ANIMATION_MAX_FRAMES
            || frames.iter().any(|frame| frame.len() != crate::screen::SCREEN_BYTES))
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let mut state = state.write();
    state.display_control = control.clone();
    state.display_since = std::time::Instant::now();
    state.display_frame = None;
    state.display_changed.notify_one();
    Ok(Json(control.answer()))
}

/// Whether this daemon takes a window's lighting: an older daemon answers 404 here.
async fn lighting_info(State(state): State<AppState>) -> std::result::Result<Json<bool>, StatusCode> {
    Ok(Json(state.read().lighting.is_some()))
}

/// A window's lighting request, for the daemon's lighting loop. As the display control: native loopback client
/// only, never a browser.
async fn lighting_request(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<crate::device_state::LightingRequest>,
) -> std::result::Result<Json<bool>, (StatusCode, String)> {
    if headers.contains_key(header::ORIGIN)
        || headers.get("x-opengg-display").and_then(|value| value.to_str().ok()) != Some("1")
    {
        return Err((StatusCode::FORBIDDEN, String::new()));
    }
    let Some(lighting) = state.read().lighting.clone() else {
        return Err((
            StatusCode::SERVICE_UNAVAILABLE,
            "This daemon does not drive the lighting".to_string(),
        ));
    };
    let (request, answer) = request.into_lighting();
    lighting
        .send(request)
        .map_err(|_| (StatusCode::SERVICE_UNAVAILABLE, "The lighting loop stopped".to_string()))?;
    if let Some(answer) = answer {
        // The loop takes requests at its frame rate; a per-key frame is one HID write.
        match tokio::time::timeout(std::time::Duration::from_secs(5), answer).await {
            Ok(Ok(Ok(()))) => {}
            Ok(Ok(Err(error))) => return Err((StatusCode::CONFLICT, error)),
            Ok(Err(_)) | Err(_) => {
                return Err((StatusCode::GATEWAY_TIMEOUT, "The daemon did not answer".to_string()));
            }
        }
    }
    Ok(Json(true))
}

type AppState = Arc<RwLock<ServerState>>;

/// Check if an origin is allowed for GameSense API.
fn is_origin_allowed(origin: &HeaderValue) -> bool {
    // Origin header must be valid UTF-8 and a valid URI
    let Ok(origin_str) = origin.to_str() else {
        return false;
    };

    // Parse as URI to safely extract host
    let Ok(uri) = origin_str.parse::<axum::http::Uri>() else {
        return false;
    };

    // Strictly validate host and ensure it doesn't contain a colon (port bypass)
    // Note: URI parser might sometimes treat 'localhost:evil.com' as host='localhost'
    // with a non-numeric port that it then ignores or misinterprets.
    // We also check for any characters that shouldn't be in a clean hostname.
    match uri.host() {
        Some(host) => {
            // Check for standard local hosts.
            // Note: uri.host() typically strips brackets from IPv6 addresses, but we check both
            // to be safe across different versions/implementations.
            let is_allowed_host = host == "localhost" || host == "127.0.0.1" || host == "::1" || host == "[::1]";

            // Additional check: ensure the full authority doesn't have suspicious characters
            // and if a port is present, it must be numeric.
            let is_clean = if let Some(auth) = uri.authority() {
                let auth_str = auth.as_str();
                // Find the port separator, taking into account IPv6 brackets
                let port_start = if auth_str.starts_with('[') {
                    auth_str.find("]:").map(|i| i + 1)
                } else {
                    auth_str.find(':')
                };

                if let Some(port_idx) = port_start {
                    let port_part = &auth_str[port_idx + 1..];
                    !port_part.is_empty() && port_part.chars().all(|c| c.is_ascii_digit())
                } else {
                    true
                }
            } else {
                true
            };

            is_allowed_host && is_clean
        }
        None => false,
    }
}

/// Server info endpoint.
async fn server_info() -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "address": "127.0.0.1",
        "encrypted_address": null,
        "sse_address": null,
        "version": "4.0.0"
    }))
}

/// Register a game.
async fn register_game(
    State(state): State<AppState>,
    Json(metadata): Json<GameMetadata>,
) -> (StatusCode, Json<ApiResponse>) {
    let mut state = state.write();

    info!("Registering game: {} ({})", metadata.game_display_name, metadata.game);

    state.games.insert(Arc::new(metadata.game.clone()), metadata);

    (StatusCode::OK, Json(ApiResponse::success()))
}

/// Bind or register an event handler.
async fn bind_event(
    State(state): State<AppState>,
    Json(binding): Json<EventBinding>,
) -> (StatusCode, Json<ApiResponse>) {
    let mut state = state.write();

    debug!("Binding event: {}:{}", binding.game, binding.event);

    // Reuse existing Arc<String> keys to avoid allocations on hot paths
    let game_key = state
        .games
        .get_key_value(&binding.game)
        .map(|(k, _)| Arc::clone(k))
        .or_else(|| state.bindings.get_key_value(&binding.game).map(|(k, _)| Arc::clone(k)))
        .unwrap_or_else(|| Arc::new(binding.game.clone()));

    let game_bindings = state.bindings.entry(game_key).or_default();

    let event_key = game_bindings
        .get_key_value(&binding.event)
        .map(|(k, _)| Arc::clone(k))
        .unwrap_or_else(|| Arc::new(binding.event.clone()));

    game_bindings.insert(event_key, binding);

    (StatusCode::OK, Json(ApiResponse::success()))
}

/// Handle a game event.
async fn game_event(State(state): State<AppState>, Json(event): Json<GameEvent>) -> (StatusCode, Json<ApiResponse>) {
    debug!("Game event: {}:{} = {}", event.game, event.event, event.data.value);

    dispatch_event(&state, &event);

    (StatusCode::OK, Json(ApiResponse::success()))
}

/// Store the event value and run the handlers bound to it.
fn dispatch_event(state: &AppState, event: &GameEvent) {
    // Store the event value with write lock (brief critical section)
    {
        let mut state_write = state.write();

        let game_key = state_write
            .bindings
            .get_key_value(&event.game)
            .map(|(k, _)| Arc::clone(k))
            .or_else(|| state_write.games.get_key_value(&event.game).map(|(k, _)| Arc::clone(k)))
            .unwrap_or_else(|| Arc::new(event.game.clone()));

        let game_events = state_write.event_values.entry(game_key).or_default();

        let event_key = game_events
            .get_key_value(&event.event)
            .map(|(k, _)| Arc::clone(k))
            .unwrap_or_else(|| Arc::new(event.event.clone()));

        game_events.insert(event_key, event.data.value);
    } // Write lock released here

    // Process handlers with read lock to allow concurrent event handling
    let state_read = state.read();
    if let Some(game_bindings) = state_read.bindings.get(&event.game)
        && let Some(binding) = game_bindings.get(&event.event)
    {
        // Process handlers
        for handler in &binding.handlers {
            process_handler(handler, event.data.value, event.data.frame.as_ref(), &state_read);
        }
    }
}

/// Process a handler with the given value.
fn process_handler(
    handler: &Handler,
    value: i32,
    frame: Option<&HashMap<String, serde_json::Value>>,
    state: &ServerState,
) {
    match handler {
        Handler::RgbPerKeyZones { zone, color, .. } | Handler::Keyboard { zone, color, .. } => {
            if let Some((r, g, b)) = compute_color(color, value) {
                debug!("Setting {} to RGB({}, {}, {})", zone, r, g, b);
                if let Some(ref callback) = state.rgb_callback {
                    callback(zone, r, g, b);
                }
            }
        }
        Handler::Screen { zone, datas } => {
            debug!("Screen update for zone {}: {:?}", zone, datas);

            // A line either carries its own text or points at a key of the
            // event frame, the way the GG bindings do.
            let mut lines = Vec::new();
            let mut icon_id = None;
            for line in datas.iter().flatten() {
                if icon_id.is_none() {
                    icon_id = line.icon_id;
                }
                let text = line
                    .context_frame_key
                    .as_ref()
                    .and_then(|key| frame.and_then(|frame| frame.get(key)))
                    .and_then(|value| value.as_str())
                    .or(line.text.as_deref())
                    .unwrap_or_default();

                debug!("  line {}: {}", line.line, text);
                lines.push(text.to_string());
            }

            if let Some(callback) = &state.screen_callback {
                let event = crate::screen::ScreenEvent { icon_id, lines };
                callback(&event);
            }
        }
        Handler::Tactile { zone, mode } => {
            debug!("Tactile event for zone {}: {:?}", zone, mode);
        }
    }
}

/// Compute color from handler and value.
fn compute_color(color: &ColorHandler, value: i32) -> Option<(u8, u8, u8)> {
    match color {
        ColorHandler::Static { red, green, blue } => Some((*red, *green, *blue)),

        ColorHandler::Gradient { gradient } => {
            let val = value.clamp(0, 100);
            let r = gradient.zero.red as i32 + ((gradient.hundred.red as i32 - gradient.zero.red as i32) * val) / 100;
            let g =
                gradient.zero.green as i32 + ((gradient.hundred.green as i32 - gradient.zero.green as i32) * val) / 100;
            let b =
                gradient.zero.blue as i32 + ((gradient.hundred.blue as i32 - gradient.zero.blue as i32) * val) / 100;
            Some((r as u8, g as u8, b as u8))
        }

        ColorHandler::Range { color: ranges } => {
            for range in ranges {
                if value >= range.low && value <= range.high {
                    return Some((range.color.red, range.color.green, range.color.blue));
                }
            }
            None
        }
    }
}

/// Handle heartbeat.
async fn heartbeat(State(_state): State<AppState>, Json(hb): Json<Heartbeat>) -> (StatusCode, Json<ApiResponse>) {
    debug!("Heartbeat from: {}", hb.game);
    (StatusCode::OK, Json(ApiResponse::success()))
}

/// Remove a game.
async fn remove_game(State(state): State<AppState>, Json(req): Json<RemoveGame>) -> (StatusCode, Json<ApiResponse>) {
    let mut state = state.write();

    info!("Removing game: {}", req.game);

    state.games.remove(&req.game);
    state.bindings.remove(&req.game);
    state.event_values.remove(&req.game);

    (StatusCode::OK, Json(ApiResponse::success()))
}

/// Remove an event.
async fn remove_event(State(state): State<AppState>, Json(req): Json<RemoveEvent>) -> (StatusCode, Json<ApiResponse>) {
    let mut state = state.write();

    debug!("Removing event: {}:{}", req.game, req.event);

    if let Some(game_bindings) = state.bindings.get_mut(&req.game) {
        game_bindings.remove(&req.event);
    }

    (StatusCode::OK, Json(ApiResponse::success()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn lighting_requests_reach_the_daemon_loop_from_native_clients_only() {
        use crate::device_state::{DeviceId, Lighting, LightingRequest};
        let server = GameSenseServer::new("127.0.0.1", 0).unwrap();
        let device = DeviceId {
            vendor_id: 0x1038,
            product_id: 0x1640,
            interface_number: 1,
            serial_number: None,
            path: None,
        };
        let paint = || {
            Json(LightingRequest::Paint {
                device: device.clone(),
                effect: crate::rgb::Effect::Off,
                brightness: 40,
            })
        };
        let mut headers = HeaderMap::new();
        headers.insert("x-opengg-display", HeaderValue::from_static("1"));

        // A daemon without a lighting loop says so.
        let unavailable = lighting_request(State(server.state.clone()), headers.clone(), paint()).await;
        assert_eq!(unavailable.unwrap_err().0, StatusCode::SERVICE_UNAVAILABLE);
        assert!(!lighting_info(State(server.state.clone())).await.unwrap().0);

        let (lighting, mut incoming) = tokio::sync::mpsc::unbounded_channel();
        server.set_lighting(lighting);
        assert!(lighting_info(State(server.state.clone())).await.unwrap().0);

        let browser = {
            let mut headers = headers.clone();
            headers.insert(header::ORIGIN, HeaderValue::from_static("http://localhost"));
            headers
        };
        for rejected in [HeaderMap::new(), browser] {
            let answer = lighting_request(State(server.state.clone()), rejected, paint()).await;
            assert_eq!(answer.unwrap_err().0, StatusCode::FORBIDDEN);
        }
        assert!(incoming.try_recv().is_err());

        assert!(
            lighting_request(State(server.state.clone()), headers, paint())
                .await
                .is_ok()
        );
        match incoming.try_recv() {
            Ok(Lighting::Paint {
                device: sent,
                effect,
                brightness,
            }) => {
                assert_eq!(sent, device);
                assert_eq!(effect, crate::rgb::Effect::Off);
                assert_eq!(brightness, 40);
            }
            other => panic!("unexpected request: {other:?}"),
        }
    }

    #[test]
    fn display_screen_selection_uses_live_values_and_never_an_unrelated_fallback() {
        let mut pictures = HashMap::new();
        let mut cpu = crate::screen::ScreenBitmap::new();
        cpu.set_pixel(0, 0, true);
        pictures.insert(MonitorScreen::Cpu.icon(), cpu.clone());
        let selected = DisplayControl::Screen {
            event: MonitorScreen::Gpu,
        };
        let (icon, missing) = selected.pinned_picture(&pictures).unwrap();
        assert_eq!(icon, MonitorScreen::Gpu.icon());
        assert_ne!(missing, cpu);
        let mut gpu = crate::screen::ScreenBitmap::new();
        gpu.set_pixel(100, 20, true);
        pictures.insert(icon, gpu.clone());
        assert_eq!(selected.pinned_picture(&pictures).unwrap().1, gpu);
        gpu.set_pixel(101, 20, true);
        pictures.insert(icon, gpu.clone());
        assert_eq!(selected.pinned_picture(&pictures).unwrap().1, gpu);
        assert!(DisplayControl::Monitor.pinned_picture(&pictures).is_none());
    }

    #[tokio::test]
    async fn display_screen_control_roundtrips_and_auto_restores_rotation() {
        let server = GameSenseServer::new("127.0.0.1", 0).unwrap();
        let mut headers = HeaderMap::new();
        headers.insert("x-opengg-display", HeaderValue::from_static("1"));
        for event in [
            MonitorScreen::Cpu,
            MonitorScreen::Gpu,
            MonitorScreen::Ram,
            MonitorScreen::Temperature,
        ] {
            let value = serde_json::json!({"mode": "screen", "event": event.event()});
            let control: DisplayControl = serde_json::from_value(value).unwrap();
            assert!(
                set_display_control(State(server.state.clone()), headers.clone(), Json(control))
                    .await
                    .is_ok()
            );
            assert!(
                matches!(server.display_control(), DisplayControl::Screen { event: selected } if selected == event)
            );
        }
        assert!(
            serde_json::from_value::<DisplayControl>(serde_json::json!({"mode":"screen","event":"unknown"})).is_err()
        );
        assert!(
            set_display_control(State(server.state.clone()), headers, Json(DisplayControl::Monitor))
                .await
                .is_ok()
        );
        assert!(matches!(server.display_control(), DisplayControl::Monitor));
    }

    #[tokio::test]
    async fn display_control_switches_image_and_monitor_without_profile_writes() {
        let server = GameSenseServer::new("127.0.0.1", 0).unwrap();
        assert!(matches!(server.display_control(), DisplayControl::Monitor));
        let mut headers = HeaderMap::new();
        headers.insert("x-opengg-display", HeaderValue::from_static("1"));
        let mut bytes = vec![0; crate::screen::SCREEN_BYTES];
        bytes[0] = 0x80;
        bytes[639] = 0x01;
        assert!(
            set_display_control(
                State(server.state.clone()),
                headers.clone(),
                Json(DisplayControl::Image { bytes: bytes.clone() }),
            )
            .await
            .is_ok()
        );
        let picture = server.display_control().picture().unwrap();
        assert_eq!(picture.data().as_slice(), bytes);
        assert!(picture.pixel(0, 0));
        assert!(picture.pixel(127, 39));
        assert!(
            set_display_control(State(server.state.clone()), headers, Json(DisplayControl::Monitor))
                .await
                .is_ok()
        );
        assert!(server.display_control().picture().is_none());
    }

    #[tokio::test]
    async fn display_control_rejects_browser_requests_and_bad_dimensions_without_changing_mode() {
        let server = GameSenseServer::new("127.0.0.1", 0).unwrap();
        let update = || Json(DisplayControl::Image { bytes: vec![0; 640] });
        let missing_header = set_display_control(State(server.state.clone()), HeaderMap::new(), update()).await;
        assert!(matches!(missing_header, Err(StatusCode::FORBIDDEN)));
        let mut headers = HeaderMap::new();
        headers.insert("x-opengg-display", HeaderValue::from_static("1"));
        headers.insert(header::ORIGIN, HeaderValue::from_static("http://localhost"));
        let browser = set_display_control(State(server.state.clone()), headers.clone(), update()).await;
        assert!(matches!(browser, Err(StatusCode::FORBIDDEN)));
        headers.remove(header::ORIGIN);
        let invalid = set_display_control(
            State(server.state.clone()),
            headers,
            Json(DisplayControl::Image { bytes: vec![0; 639] }),
        )
        .await;
        assert!(matches!(invalid, Err(StatusCode::BAD_REQUEST)));
        assert!(matches!(server.display_control(), DisplayControl::Monitor));
    }

    #[tokio::test]
    async fn display_status_starts_empty_and_returns_the_acknowledged_bytes() {
        let server = GameSenseServer::new("127.0.0.1", 0).unwrap();
        assert!(display_frame(State(server.state.clone())).await.0.is_none());
        let bytes = vec![0x5a; 640];
        server.record_display_frame(DisplayFrame {
            bytes: bytes.clone(),
            icon: Some(43),
            device: "Apex Pro (2024)".to_string(),
            written_at_ms: 1234,
            max_age_ms: 5000,
        });
        let frame = display_frame(State(server.state.clone())).await.0.unwrap();
        assert_eq!(frame.bytes, bytes);
        assert_eq!(frame.icon, Some(43));
        assert_eq!(frame.written_at_ms, 1234);
    }

    /// Serve the router on an ephemeral port (without `run`, so coreProps.json is never written)
    /// and return the raw response head for a `GET /` carrying the given `Origin`.
    async fn get_with_origin(origin: &str) -> String {
        use std::io::{Read, Write};

        let server = GameSenseServer::new("127.0.0.1", 0).unwrap();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let router = server.router();
        let serve = tokio::spawn(async move { axum::serve(listener, router).await });

        let origin = origin.to_string();
        let response = tokio::task::spawn_blocking(move || {
            let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
            let request =
                format!("GET / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: {origin}\r\nConnection: close\r\n\r\n");
            stream.write_all(request.as_bytes()).unwrap();
            let mut response = String::new();
            stream.read_to_string(&mut response).unwrap();
            response
        })
        .await
        .unwrap();
        serve.abort();
        response.to_lowercase()
    }

    #[tokio::test]
    async fn test_cors_rejects_foreign_origin() {
        let response = get_with_origin("http://evil.example").await;
        assert!(response.starts_with("http/1.1 200"), "unexpected response: {response}");
        assert!(
            !response.contains("access-control-allow-origin"),
            "foreign origin must not receive CORS headers: {response}"
        );
    }

    #[tokio::test]
    async fn test_cors_allows_localhost_origins() {
        for origin in ["http://localhost:3000", "http://127.0.0.1:3000"] {
            let response = get_with_origin(origin).await;
            assert!(
                response.contains(&format!("access-control-allow-origin: {origin}")),
                "{origin} should be allowed: {response}"
            );
        }
    }

    #[tokio::test]
    async fn test_local_event_reaches_the_handlers() {
        let server = GameSenseServer::new("127.0.0.1", 0).unwrap();

        server.register_local_game(GameMetadata {
            game: "STATS".to_string(),
            game_display_name: "System Monitor".to_string(),
            developer: "SteelSeries".to_string(),
            deinitialize_timer_length_ms: None,
        });

        server.bind_local_event(EventBinding {
            game: "STATS".to_string(),
            event: "UPDATE-CPU-STATS".to_string(),
            min_value: 0,
            max_value: 100,
            icon_id: Some(27),
            handlers: vec![Handler::Keyboard {
                zone: "one".to_string(),
                color: ColorHandler::Static {
                    red: 255,
                    green: 0,
                    blue: 0,
                },
                mode: None,
            }],
        });

        let seen = Arc::new(parking_lot::Mutex::new(Vec::new()));
        let recorder = seen.clone();
        server
            .set_rgb_callback(move |zone, r, g, b| {
                recorder.lock().push((zone.to_string(), r, g, b));
            })
            .await;

        server.emit_local_event(&GameEvent {
            game: "STATS".to_string(),
            event: "UPDATE-CPU-STATS".to_string(),
            data: EventData {
                value: 42,
                frame: Some(HashMap::from([("title".to_string(), serde_json::json!("CPU"))])),
            },
        });

        assert_eq!(
            seen.lock().as_slice(),
            &[("one".to_string(), 255u8, 0u8, 0u8)],
            "the locally emitted event must reach the bound handler"
        );
    }

    #[test]
    fn test_server_new() {
        // Valid address
        let server = GameSenseServer::new("127.0.0.1", 0);
        assert!(server.is_ok());
        assert_eq!(server.unwrap().address().ip().to_string(), "127.0.0.1");

        // Valid IPv6 address
        let server_v6 = GameSenseServer::new("[::1]", 0);
        assert!(server_v6.is_ok());
        assert_eq!(server_v6.unwrap().address().ip().to_string(), "::1");
    }

    #[test]
    fn test_server_new_invalid_address() {
        // Invalid host
        let result = GameSenseServer::new("invalid_host", 8080);
        assert!(matches!(result, Err(Error::GameSense(ref m)) if m.contains("Invalid bind address")));

        // Empty host
        let result = GameSenseServer::new("", 8080);
        assert!(matches!(result, Err(Error::GameSense(ref m)) if m.contains("Invalid bind address")));

        // Invalid IP format
        let result = GameSenseServer::new("127.0.0.1.1", 8080);
        assert!(matches!(result, Err(Error::GameSense(ref m)) if m.contains("Invalid bind address")));
    }

    #[test]
    fn test_cors_origin_predicate() {
        use axum::http::HeaderValue;

        // Allowed origins
        assert!(is_origin_allowed(&HeaderValue::from_static("http://localhost")));
        assert!(is_origin_allowed(&HeaderValue::from_static("https://localhost")));
        assert!(is_origin_allowed(&HeaderValue::from_static("http://localhost:8080")));
        assert!(is_origin_allowed(&HeaderValue::from_static("http://127.0.0.1")));
        assert!(is_origin_allowed(&HeaderValue::from_static("http://127.0.0.1:3000")));
        assert!(is_origin_allowed(&HeaderValue::from_static("http://[::1]")));
        assert!(is_origin_allowed(&HeaderValue::from_static("http://[::1]:1234")));

        // Malicious or invalid origins
        assert!(!is_origin_allowed(&HeaderValue::from_static(
            "http://localhost.evil.com"
        )));
        assert!(!is_origin_allowed(&HeaderValue::from_static(
            "http://127.0.0.1.attacker.com"
        )));
        assert!(!is_origin_allowed(&HeaderValue::from_static(
            "http://localhost:evil.com"
        )));
        assert!(!is_origin_allowed(&HeaderValue::from_static("http://not-localhost")));
        assert!(!is_origin_allowed(&HeaderValue::from_static("http://192.168.1.1")));
        assert!(!is_origin_allowed(&HeaderValue::from_static("null")));
        assert!(!is_origin_allowed(&HeaderValue::from_static("")));
    }

    #[test]
    #[cfg(unix)]
    fn test_secure_json_write() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let temp_dir = temp.path().join("gamesense");
        let target_path = temp_dir.join("coreProps.json");

        // Write content
        let props = serde_json::json!({ "test": true });

        // This should create the directory securely and write the file
        GameSenseServer::write_secure_json(&target_path, &props)?;

        // Verify directory
        let metadata = std::fs::symlink_metadata(&temp_dir)?;
        assert!(metadata.is_dir());
        assert_eq!(metadata.uid(), rustix::process::getuid().as_raw());
        // Verify secure permissions (0o700)
        assert_eq!(metadata.permissions().mode() & 0o777, 0o700);

        // Verify file
        let file_metadata = std::fs::symlink_metadata(&target_path)?;
        // Verify secure permissions (0o600)
        assert_eq!(file_metadata.permissions().mode() & 0o777, 0o600);
        assert!(!file_metadata.file_type().is_symlink());

        Ok(())
    }
    #[test]
    fn keyboard_mode_gives_no_picture() {
        let control: DisplayControl = serde_json::from_value(serde_json::json!({"mode": "keyboard"})).unwrap();
        assert!(matches!(control, DisplayControl::Keyboard));
        assert!(control.picture().is_none());
        assert!(control.pinned_picture(&HashMap::new()).is_none());
        let server = GameSenseServer::new("127.0.0.1", 0).unwrap();
        server.set_display_control(DisplayControl::Keyboard);
        assert!(matches!(server.display_control(), DisplayControl::Keyboard));
    }
    #[test]
    fn the_screen_starts_as_the_user_left_it() {
        use crate::config::{ScreenMode, StatsConfig, encode_screen_image};
        let mut stats = StatsConfig::default();
        assert!(matches!(DisplayControl::from_saved(&stats), DisplayControl::Monitor));
        stats.screen_event = "UPDATE-GPU-STATS".to_string();
        assert!(matches!(
            DisplayControl::from_saved(&stats),
            DisplayControl::Screen {
                event: MonitorScreen::Gpu
            }
        ));
        stats.screen_mode = ScreenMode::Off;
        assert!(matches!(DisplayControl::from_saved(&stats), DisplayControl::Keyboard));
        // Image without a drawing yet: the cycle.
        stats.screen_mode = ScreenMode::Image;
        assert!(matches!(DisplayControl::from_saved(&stats), DisplayControl::Monitor));
        let mut drawing = crate::screen::ScreenBitmap::new();
        drawing.set_pixel(3, 7, true);
        drawing.set_pixel(127, 39, true);
        stats.screen_image = Some(encode_screen_image(drawing.data()));
        let control = DisplayControl::from_saved(&stats);
        let back = control.picture().expect("the drawing");
        assert_eq!(back.data(), drawing.data(), "the drawing comes back pixel for pixel");
    }
    #[test]
    fn an_animation_steps_every_100_ms_and_loops() {
        let frames: Vec<Vec<u8>> = (0u8..3).map(|n| vec![n; 640]).collect();
        let control = DisplayControl::Animation { frames };
        let at = |ms| control.frame_at(std::time::Duration::from_millis(ms)).unwrap();
        assert_eq!(at(0).0, 0);
        assert_eq!(at(99).0, 0);
        assert_eq!(at(100).0, 1);
        assert_eq!(at(250).0, 2);
        assert_eq!(at(300).0, 0, "after the last picture, the first again");
        assert_eq!(at(150).1.data(), &[1u8; 640][..]);
        assert!(DisplayControl::Monitor.frame_at(std::time::Duration::ZERO).is_none());
        let back: DisplayControl =
            serde_json::from_value(serde_json::json!({"mode": "animation", "frames": [vec![0u8; 640]]})).unwrap();
        assert!(matches!(back, DisplayControl::Animation { frames } if frames.len() == 1));
    }

    #[tokio::test]
    async fn animations_are_checked_before_they_play() {
        let server = GameSenseServer::new("127.0.0.1", 0).unwrap();
        let mut headers = HeaderMap::new();
        headers.insert("x-opengg-display", HeaderValue::from_static("1"));
        let send = |frames: Vec<Vec<u8>>| {
            set_display_control(
                State(server.state.clone()),
                headers.clone(),
                Json(DisplayControl::Animation { frames }),
            )
        };
        assert!(send(Vec::new()).await.is_err(), "no picture");
        assert!(send(vec![vec![0; 639]]).await.is_err(), "a picture of the wrong size");
        assert!(
            send(vec![vec![0; 640]; ANIMATION_MAX_FRAMES + 1]).await.is_err(),
            "over GG's 600"
        );
        let Json(answer) = send(vec![vec![0; 640]; ANIMATION_MAX_FRAMES]).await.unwrap();
        assert!(
            matches!(answer, DisplayControl::Animation { frames } if frames.is_empty()),
            "answered without its pictures"
        );
        assert!(
            matches!(server.display_control(), DisplayControl::Animation { frames } if frames.len() == ANIMATION_MAX_FRAMES)
        );
    }
}
