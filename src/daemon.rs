use tracing::{debug, info, warn};

use crate::cli::parse_zone_number;
use crate::deduped_devices;

use opengg::Result;
use opengg::config::Config;
use opengg::device_state::{DeviceId, DeviceStateStore, KeyboardState, Lighting};
use opengg::devices::headsets::Headset;
use opengg::devices::keyboards::Keyboard;
use opengg::devices::{
    DeviceInfo, DeviceManager, DeviceType,
    discovery::{DeviceFingerprint, HotPlugEvent, print_device_summary},
};
use opengg::gamesense::GameSenseServer;
use opengg::profiles::ProfileManager;
use opengg::rgb::{Color, Effect, RgbController};

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::RwLock;

pub(crate) async fn cmd_server(port: u16) -> Result<()> {
    info!("Starting GameSense server on port {}", port);

    let server = GameSenseServer::new("127.0.0.1", port)?;
    server.run().await?;

    Ok(())
}

/// Daemon state for managing connected devices and RGB controllers.
pub(crate) struct DaemonState {
    keyboards: HashMap<String, (Box<dyn Keyboard>, RgbController, DeviceInfo)>,
    headsets: HashMap<String, (Box<dyn Headset>, DeviceInfo)>,
    gamesense_overlays: Arc<HashMap<String, (Color, std::time::Instant)>>, // zone -> (color, expiry)
    /// Device fingerprints for tracking devices across reconnections
    device_fingerprints: HashMap<String, DeviceFingerprint>,
    /// Profile manager for applying settings to reconnected devices
    profile_manager: Option<ProfileManager>,
    /// State store for persisting device states
    state_store: DeviceStateStore,
    /// Which keyboards another program lights: opengg does not paint them.
    external: ExternalLighting,
}

/// Which keyboards another program lights, each keyboard on its own (`[devices."…"] external` in config.toml).
#[derive(Default)]
struct ExternalLighting {
    /// What a keyboard without a section of its own gets (`[lighting] external`).
    default: bool,
    /// Each keyboard's own choice, by `config::device_key`.
    devices: HashMap<String, bool>,
}

impl ExternalLighting {
    fn from_config(config: &Config) -> Self {
        Self {
            default: config.lighting.external,
            devices: config
                .devices
                .iter()
                .map(|(key, settings)| (key.clone(), settings.external))
                .collect(),
        }
    }

    fn key(vendor_id: u16, product_id: u16, serial: Option<&str>) -> String {
        opengg::config::device_key(vendor_id, product_id, serial)
    }

    fn of_info(&self, info: &DeviceInfo) -> bool {
        let key = Self::key(info.vendor_id, info.product_id, info.serial_number.as_deref());
        self.devices.get(&key).copied().unwrap_or(self.default)
    }

    fn of_device(&self, device: &DeviceId) -> bool {
        let key = Self::key(device.vendor_id, device.product_id, device.serial_number.as_deref());
        self.devices.get(&key).copied().unwrap_or(self.default)
    }

    fn set(&mut self, device: &DeviceId, external: bool) {
        let key = Self::key(device.vendor_id, device.product_id, device.serial_number.as_deref());
        self.devices.insert(key, external);
    }
}

impl DaemonState {
    async fn new(external: ExternalLighting) -> Result<Self> {
        let state_store = DeviceStateStore::new_async().await?;
        let profile_manager = ProfileManager::new().await.ok(); // Optional - don't fail if profiles unavailable

        Ok(Self {
            keyboards: HashMap::new(),
            headsets: HashMap::new(),
            gamesense_overlays: Arc::new(HashMap::new()),
            device_fingerprints: HashMap::new(),
            profile_manager,
            state_store,
            external,
        })
    }

    /// Handle device addition event
    async fn handle_device_added(
        &mut self,
        device_manager: &DeviceManager,
        fingerprint: &DeviceFingerprint,
        info: &DeviceInfo,
    ) -> Result<()> {
        let serial = info.serial_number.clone().unwrap_or_else(|| "unknown".to_string());

        if opengg::devices::is_detect_only(info.product_id) {
            info!("Hot-plug: {} detected (detect-only, not opened)", info.name);
            return Ok(());
        }

        match info.device_type {
            DeviceType::Keyboard => {
                info!("Hot-plug: Adding keyboard: {} ({})", info.name, fingerprint.to_id());

                // Open the keyboard device
                match device_manager.open_keyboard(info) {
                    Ok(mut keyboard) => {
                        // Initialize the device
                        if let Err(e) = keyboard.initialize() {
                            warn!("Failed to initialize keyboard {}: {}", info.name, e);
                            return Err(e);
                        }

                        let zone_count = keyboard.zone_count();
                        let mut rgb_controller = RgbController::new(zone_count);

                        // Try to restore state from state store
                        let device_id = DeviceId::from(info);
                        if self.external.of_info(info) {
                            // Another program manages the lights: opengg does
                            // not touch them.
                            info!("{} is left to the program that manages the lights", info.name);
                        } else if let Some(device_state) = self.state_store.get(&device_id) {
                            if let Some(ref keyboard_state) = device_state.keyboard {
                                rgb_controller.set_effect(keyboard_state.effect.clone());
                                rgb_controller.set_brightness(keyboard_state.brightness as f32 / 100.0);

                                // Apply the restored effect if it's static
                                match &keyboard_state.effect {
                                    Effect::Static { color } => {
                                        if let Err(e) = keyboard.set_color(*color).await {
                                            warn!("Failed to apply restored color to {}: {}", info.name, e);
                                        }
                                    }
                                    Effect::Off => {
                                        if let Err(e) = keyboard.set_color(Color::BLACK).await {
                                            warn!("Failed to turn off {}: {}", info.name, e);
                                        }
                                    }
                                    _ => {
                                        info!(
                                            "Restored animated effect for {} (will be applied by animation loop)",
                                            info.name
                                        );
                                    }
                                }

                                info!(
                                    "Restored state for {}: brightness={}%, effect={:?}",
                                    info.name, keyboard_state.brightness, keyboard_state.effect
                                );
                            }
                        } else if let Some(ref profile_manager) = self.profile_manager {
                            // Try to apply default profile
                            Self::apply_default_profile(profile_manager, keyboard.as_mut(), &mut rgb_controller, info)
                                .await;
                        }

                        // Store device information
                        self.keyboards
                            .insert(serial.clone(), (keyboard, rgb_controller, info.clone()));
                        self.device_fingerprints.insert(serial, fingerprint.clone());

                        info!("Successfully added keyboard: {} (zones: {})", info.name, zone_count);
                    }
                    Err(e) => {
                        warn!("Failed to open keyboard {}: {}", info.name, e);
                        return Err(e);
                    }
                }
            }
            DeviceType::Headset if !opengg::devices::whitelist::is_allowed_headset(info.product_id) => {
                debug!("Hot-plug: Ignoring headset (not tested end to end): {}", info.name);
            }
            DeviceType::Headset => {
                info!("Hot-plug: Adding headset: {} ({})", info.name, fingerprint.to_id());

                match device_manager.open_headset(info) {
                    Ok(mut headset) => {
                        // Initialize the device
                        if let Err(e) = headset.initialize() {
                            warn!("Failed to initialize headset {}: {}", info.name, e);
                            return Err(e);
                        }

                        // Store device information
                        self.headsets.insert(serial.clone(), (headset, info.clone()));
                        self.device_fingerprints.insert(serial, fingerprint.clone());

                        info!("Successfully added headset: {}", info.name);
                    }
                    Err(e) => {
                        warn!("Failed to open headset {}: {}", info.name, e);
                        return Err(e);
                    }
                }
            }
            DeviceType::Mouse => {
                debug!("Hot-plug: Ignoring mouse (not managed by the daemon): {}", info.name);
            }
            DeviceType::Unknown => {
                debug!("Hot-plug: Ignoring unknown device: {}", info.name);
            }
        }

        Ok(())
    }

    async fn apply_default_profile(
        profile_manager: &ProfileManager,
        keyboard: &mut dyn Keyboard,
        rgb_controller: &mut RgbController,
        info: &DeviceInfo,
    ) {
        let Some(default_profile) = profile_manager.get("default") else {
            return;
        };
        let Some(ref keyboard_profile) = default_profile.keyboard else {
            return;
        };

        rgb_controller.set_effect(keyboard_profile.effect.clone());
        rgb_controller.set_brightness(keyboard_profile.brightness as f32 / 100.0);

        match &keyboard_profile.effect {
            Effect::Static { color } => {
                if let Err(e) = keyboard.set_color(*color).await {
                    warn!("Failed to apply default profile color to {}: {}", info.name, e);
                }
            }
            Effect::Off => {
                if let Err(e) = keyboard.set_color(Color::BLACK).await {
                    warn!("Failed to turn off {} (default profile): {}", info.name, e);
                }
            }
            _ => {
                info!(
                    "Applied default animated profile for {} (will be handled by animation loop)",
                    info.name
                );
            }
        }

        info!(
            "Applied default profile to {}: brightness={}%, effect={:?}",
            info.name, keyboard_profile.brightness, keyboard_profile.effect
        );
    }

    /// Get current device count for monitoring
    fn device_count(&self) -> usize {
        self.keyboards.len() + self.headsets.len()
    }

    /// Get list of connected device names
    fn device_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .keyboards
            .values()
            .map(|(_, _, info)| info.name.to_string())
            .collect();

        names.extend(self.headsets.values().map(|(_, info)| info.name.to_string()));
        names
    }
}

/// Run the daemon inside the window's process, on a thread with a runtime of its own (the window needs the main
/// thread). The window tells it what to paint over the channel returned.
#[cfg(feature = "gui")]
pub(crate) fn spawn_in_thread() -> tokio::sync::mpsc::UnboundedSender<Lighting> {
    let (requests, incoming) = tokio::sync::mpsc::unbounded_channel();
    std::thread::Builder::new()
        .name("opengg-daemon".to_string())
        .spawn(|| {
            let Ok(runtime) = tokio::runtime::Builder::new_multi_thread().enable_all().build() else {
                return;
            };
            runtime.block_on(async {
                let Ok(manager) = crate::new_device_manager() else {
                    return;
                };
                let _ = cmd_daemon(manager, Some(incoming)).await;
            });
        })
        .ok();
    requests
}

pub(crate) async fn cmd_daemon(
    mut manager: DeviceManager,
    rgb_requests: Option<tokio::sync::mpsc::UnboundedReceiver<Lighting>>,
) -> Result<()> {
    // One daemon feeds the screens and owns the GameSense port. A second one
    // would write the same frames over the first and lose the port, so it
    // leaves the keyboards to the daemon that is already there. This is what
    // keeps the autostart entry and a daemon started by hand from colliding.
    let Some(_claim) = crate::instance::claim() else {
        info!("Another OpenGG daemon is already running; leaving the devices to it");
        return Ok(());
    };

    info!("Starting SteelSeries GG daemon");

    let config = Config::load_async().await?;

    // Apply saved polling rates
    apply_saved_poll_rates(&config).await;

    // Initialize daemon state
    let daemon_state = Arc::new(RwLock::new(
        DaemonState::new(ExternalLighting::from_config(&config)).await?,
    ));

    // Set up and start hot-plug monitoring
    let hotplug_stop_tx = setup_hotplug_monitoring(&mut manager, daemon_state.clone()).await?;

    // Discover and open devices initially
    if !initialize_devices(&manager, daemon_state.clone()).await {
        tokio::spawn(retry_unopened_devices(daemon_state.clone()));
    }

    // The pictures of the screen events go to the screen writer over a channel
    // of its own: the state lock belongs to the animation loop, and waiting for
    // it would push the cycle of the screen over its period.
    let (screen_pictures_tx, screen_pictures_rx) = tokio::sync::mpsc::unbounded_channel();

    // The lighting loop takes the requests of a window: the one in this process, and a separate window over the
    // loopback port (`opengg gui` beside the systemd service).
    let (lighting_tx, lighting_rx) = tokio::sync::mpsc::unbounded_channel();
    if let Some(mut requests) = rgb_requests {
        let lighting_tx = lighting_tx.clone();
        tokio::spawn(async move {
            while let Some(request) = requests.recv().await {
                if lighting_tx.send(request).is_err() {
                    break;
                }
            }
        });
    }

    // Start GameSense server in background if enabled
    let gamesense = start_gamesense_server(&config, daemon_state.clone(), screen_pictures_tx.clone());
    if let Some(server) = &gamesense {
        server.set_lighting(lighting_tx);
    }

    // Publish the system statistics as GameSense events
    match gamesense {
        Some(server) => {
            start_stats_producer(&config, server.clone());
            // The screen starts as the user last left it: Off, Monitor (and its statistic) or Image.
            server.set_display_control(opengg::gamesense::DisplayControl::from_saved(&config.stats));
            start_screen_writer(&config, screen_pictures_rx, server);
        }
        None if config.stats.enabled => {
            warn!("System stats producer needs the GameSense server, which is disabled");
        }
        None => {}
    }

    // Use provided device manager
    print_device_summary(&manager);

    // Load default profile if configured
    load_default_profile(&config, daemon_state.clone()).await;

    info!("Daemon running. Press Ctrl+C to stop.");

    // Spawn RGB animation loop with adaptive timing and performance monitoring
    let daemon_state_anim = daemon_state.clone();
    let animation_task = tokio::spawn(run_animation_loop(daemon_state_anim, Some(lighting_rx)));

    // Set up graceful shutdown on SIGTERM (systemd stop) and SIGINT (Ctrl+C)
    wait_for_shutdown().await?;

    // Stop hot-plug monitoring
    if let Err(e) = hotplug_stop_tx.send(()).await {
        debug!("Hot-plug monitoring task already stopped: {}", e);
    } else {
        info!("Stopped hot-plug monitoring");
    }

    // Abort animation task
    animation_task.abort();

    // Save final device states
    save_final_device_states(daemon_state).await;

    info!("Daemon stopped.");
    Ok(())
}

async fn apply_saved_poll_rates(config: &Config) {
    use opengg::pollrate::{DeviceType, PollRate, set_poll_rate};

    if let Some(mouse_hz) = config.poll_rate.mouse_hz {
        match PollRate::from_hz(mouse_hz) {
            Ok(rate) => match set_poll_rate(DeviceType::Mouse, rate).await {
                Ok(()) => info!("Applied mouse poll rate: {} Hz", mouse_hz),
                Err(e) => tracing::warn!("Failed to set mouse poll rate: {}", e),
            },
            Err(e) => {
                tracing::warn!(
                    "Configured mouse poll rate {} Hz is invalid or unsupported: {}",
                    mouse_hz,
                    e
                );
            }
        }
    }

    if let Some(keyboard_hz) = config.poll_rate.keyboard_hz {
        match PollRate::from_hz(keyboard_hz) {
            Ok(rate) => match set_poll_rate(DeviceType::Keyboard, rate).await {
                Ok(()) => info!("Applied keyboard poll rate: {} Hz", keyboard_hz),
                Err(e) => tracing::warn!("Failed to set keyboard poll rate: {}", e),
            },
            Err(e) => {
                tracing::warn!(
                    "Configured keyboard poll rate {} Hz is invalid or unsupported: {}",
                    keyboard_hz,
                    e
                );
            }
        }
    }
}

async fn setup_hotplug_monitoring(
    manager: &mut DeviceManager,
    daemon_state: Arc<RwLock<DaemonState>>,
) -> Result<tokio::sync::mpsc::Sender<()>> {
    // The callback runs outside the daemon's state: it only says which product came or went, and the task below
    // opens and closes the devices.
    let (changes_tx, changes_rx) = tokio::sync::mpsc::unbounded_channel::<(u16, bool)>();
    manager.set_hotplug_callback(move |event| match event {
        HotPlugEvent::DeviceAdded {
            fingerprint,
            info,
            timestamp,
        } => {
            info!(
                "Hot-plug event: Device added at {:.3}s: {} ({})",
                timestamp.elapsed().as_secs_f64(),
                info.name,
                fingerprint.to_id()
            );
            let _ = changes_tx.send((info.product_id, true));
        }
        HotPlugEvent::DeviceRemoved {
            fingerprint,
            last_seen,
            timestamp,
        } => {
            info!(
                "Hot-plug event: Device removed at {:.3}s: {} (last seen {:.3}s ago)",
                timestamp.elapsed().as_secs_f64(),
                fingerprint.to_id(),
                timestamp.duration_since(last_seen).as_secs_f64()
            );
            let _ = changes_tx.send((fingerprint.product_id, false));
        }
    });
    tokio::spawn(reconcile_on_hotplug(changes_rx, daemon_state));

    // Start hot-plug monitoring
    manager.start_hotplug_monitoring().await
}

/// Whether the screen writer paints this keyboard: the Apex Pro Gen 3 always (its pictures `0x61` and the hand-back
/// `0x69` are confirmed there); another keyboard with a known OLED family only in unsafe mode and once the user
/// picked an OLED mode or picture for it in the window ([`opengg::devices::keyboards::oled::oled_painted`]): a
/// separate daemon never paints one. On the wireless Apex Pro TKL models `0x61` is the lighting frame: they have no
/// family here.
fn paints_screen(info: &DeviceInfo, _keyboard: &dyn Keyboard) -> bool {
    opengg::devices::keyboards::oled::oled_painted(info.product_id)
}

/// Keep the open devices in step with the plugged ones. A device that went is closed; one that came is opened anew,
/// as at start (its saved lighting restored). A device that came back is opened anew too: the handle from before
/// it went belongs to a connection that is gone, and nothing sent through it arrives.
async fn reconcile_on_hotplug(
    mut changes: tokio::sync::mpsc::UnboundedReceiver<(u16, bool)>,
    daemon_state: Arc<RwLock<DaemonState>>,
) {
    // The first poll of the monitor reports every device as added: those are the ones opened at start.
    let started = Instant::now();
    while let Some(first) = changes.recv().await {
        // One device is several HID collections, each with its own event: let them all arrive.
        tokio::time::sleep(Duration::from_millis(500)).await;
        let mut added: Vec<u16> = Vec::new();
        let mut any = Some(first);
        while let Some((product_id, came)) = any {
            if came && !added.contains(&product_id) {
                added.push(product_id);
            }
            any = changes.try_recv().ok();
        }
        if started.elapsed() < Duration::from_secs(5) {
            continue;
        }
        // A daemon of its own learns a change of unsafe mode made in the window when a device comes or goes.
        if let Ok(config) = Config::load() {
            opengg::devices::whitelist::set_unsafe_mode(config.unsafe_mode);
        }
        let manager = match tokio::task::spawn_blocking(DeviceManager::new).await {
            Ok(Ok(manager)) => manager,
            Ok(Err(e)) => {
                warn!("Hot-plug: could not list the devices: {e}");
                continue;
            }
            Err(e) => {
                warn!("Hot-plug: could not list the devices: {e}");
                continue;
            }
        };
        let present = deduped_devices(&manager);
        let plugged: Vec<u16> = present.iter().map(|info| info.product_id).collect();
        let mut state = daemon_state.write().await;
        let stale = |product_id: u16| !plugged.contains(&product_id) || added.contains(&product_id);
        let closed: Vec<String> = state
            .keyboards
            .iter()
            .filter(|(_, (_, _, info))| stale(info.product_id))
            .map(|(key, _)| key.clone())
            .chain(
                state
                    .headsets
                    .iter()
                    .filter(|(_, (_, info))| stale(info.product_id))
                    .map(|(key, _)| key.clone()),
            )
            .collect();
        for key in &closed {
            if let Some((_, _, info)) = state.keyboards.remove(key) {
                info!("Hot-plug: closed {}", info.name);
            }
            if let Some((_, info)) = state.headsets.remove(key) {
                info!("Hot-plug: closed {}", info.name);
            }
            state.device_fingerprints.remove(key);
        }
        let open: Vec<u16> = state
            .keyboards
            .values()
            .map(|(_, _, info)| info.product_id)
            .chain(state.headsets.values().map(|(_, info)| info.product_id))
            .collect();
        for info in present {
            if open.contains(&info.product_id) {
                continue;
            }
            let fingerprint = DeviceFingerprint::from_device_info(info);
            if let Err(e) = state.handle_device_added(&manager, &fingerprint, info).await {
                warn!("Hot-plug: could not open {}: {e}", info.name);
            }
        }
    }
}

/// At login the service can start before udev gives the session access to the hidraw nodes, so the first open
/// fails with `Permission denied` and no hot-plug event follows (the device never went). Try again for a while.
async fn retry_unopened_devices(daemon_state: Arc<RwLock<DaemonState>>) {
    const ATTEMPTS: u32 = 30;
    for _ in 0..ATTEMPTS {
        tokio::time::sleep(Duration::from_secs(2)).await;
        let manager = match tokio::task::spawn_blocking(DeviceManager::new).await {
            Ok(Ok(manager)) => manager,
            _ => continue,
        };
        let mut state = daemon_state.write().await;
        let open: Vec<u16> = state
            .keyboards
            .values()
            .map(|(_, _, info)| info.product_id)
            .chain(state.headsets.values().map(|(_, info)| info.product_id))
            .collect();
        let mut missing = false;
        for info in deduped_devices(&manager) {
            if open.contains(&info.product_id) {
                continue;
            }
            let fingerprint = DeviceFingerprint::from_device_info(info);
            let before = state.device_count();
            match state.handle_device_added(&manager, &fingerprint, info).await {
                Ok(()) if state.device_count() > before => info!("Opened {} on a later attempt", info.name),
                Ok(()) => {}
                Err(e) => {
                    debug!("Still cannot open {}: {e}", info.name);
                    missing = true;
                }
            }
        }
        if !missing {
            return;
        }
    }
    warn!("Some devices could not be opened: check the udev rules (assets/) and the hidraw permissions");
}

/// Open the plugged devices; `false` when one of them could not be opened.
async fn initialize_devices(manager: &DeviceManager, daemon_state: Arc<RwLock<DaemonState>>) -> bool {
    let mut all_opened = true;
    // Deduplicated, not manager.devices(): the raw list has one entry per HID collection (up to
    // 10 for a single Apex Pro TKL 2023 on Windows), which would open the same physical control
    // endpoint multiple times and register that many independent RgbController/DeviceId entries.
    let devices_info = deduped_devices(manager);
    if devices_info.is_empty() {
        info!("No SteelSeries devices found initially");
    } else {
        let mut state = daemon_state.write().await;
        for info in devices_info {
            let fingerprint = DeviceFingerprint::from_device_info(info);
            if let Err(e) = state.handle_device_added(manager, &fingerprint, info).await {
                warn!("Failed to add initial device {}: {}", info.name, e);
                all_opened = false;
            }
        }
        let device_count = state.device_count();
        let device_names = state.device_names();
        info!("Initialized {} device(s): {}", device_count, device_names.join(", "));
    }
    all_opened
}

fn start_gamesense_server(
    config: &Config,
    daemon_state: Arc<RwLock<DaemonState>>,
    screen_pictures: tokio::sync::mpsc::UnboundedSender<(Option<u8>, opengg::screen::ScreenBitmap)>,
) -> Option<Arc<GameSenseServer>> {
    if !config.gamesense.enabled {
        info!("GameSense server disabled in config");
        return None;
    }

    let gs_bind = config.gamesense.bind_address.clone();
    let gs_port = config.gamesense.port;
    let daemon_state_clone = daemon_state.clone();

    let server = match GameSenseServer::new(&gs_bind, gs_port) {
        Ok(server) => Arc::new(server),
        Err(e) => {
            tracing::error!("Failed to create GameSense server: {}", e);
            return None;
        }
    };

    let server_task = server.clone();
    tokio::spawn(async move {
        // The screen events of the GameSense server are drawn here; the picture
        // goes to the screen writer, which puts it on a device.
        server_task.set_screen_callback(move |event| {
            let picture = event.render();
            tracing::debug!("screen event: {}", event.summary());
            // GG shows the events of its System Monitor one after the other, so
            // the picture of every event waits for the writer, which takes them
            // in turn.
            let _ = screen_pictures.send((event.icon_id, picture));
        });

        // Set RGB callback to update overlays with optimized async handling
        server_task
            .set_rgb_callback(move |zone: &str, r: u8, g: u8, b: u8| {
                let state = &daemon_state_clone; // Use reference instead of double-cloning
                let zone_owned = zone.to_string();

                // Use a more efficient approach - avoid spawning tasks for simple operations
                let color = Color::new(r, g, b);
                let expiry = std::time::Instant::now() + Duration::from_secs(30);

                // Use try_write to avoid blocking if the lock is busy
                if let Ok(mut state_guard) = state.try_write() {
                    Arc::make_mut(&mut state_guard.gamesense_overlays).insert(zone_owned.clone(), (color, expiry));
                    tracing::debug!("GameSense overlay: {} = {:?}", zone_owned, color);
                } else {
                    // If we can't get the lock immediately, spawn a task
                    let state_clone = daemon_state_clone.clone();
                    let zone_deferred = zone_owned.clone();
                    tokio::spawn(async move {
                        let mut state = state_clone.write().await;
                        Arc::make_mut(&mut state.gamesense_overlays).insert(zone_deferred.clone(), (color, expiry));
                        tracing::debug!("GameSense overlay (deferred): {} = {:?}", zone_deferred, color);
                    });
                }
            })
            .await;

        if let Err(e) = server_task.run().await {
            tracing::error!("GameSense server error: {}", e);
        }
    });

    info!(
        "GameSense server starting on {}:{}",
        config.gamesense.bind_address, config.gamesense.port
    );

    Some(server)
}

/// Put the last screen picture on the devices that carry a screen.
///
/// Uses only a driver's live GameSense writer, never a profile write/deploy.
/// A separate handle keeps screen updates off the lighting animation lock.
fn start_screen_writer(
    config: &Config,
    pictures_rx: tokio::sync::mpsc::UnboundedReceiver<(Option<u8>, opengg::screen::ScreenBitmap)>,
    server: Arc<GameSenseServer>,
) {
    // How often the picture on the panel is written again with the figures of
    // the moment.
    let interval = Duration::from_secs(config.stats.screen_interval_secs.max(1));
    // How often the statistic on the panel changes. GG holds every event of
    // its System Monitor for five seconds before it shows the next one.
    let switch_every = Duration::from_secs(config.stats.screen_switch_secs.max(1));

    let mut pictures_rx = pictures_rx;
    tokio::spawn(async move {
        // The order GG shows the events of its System Monitor in: CPU, GPU, RAM
        // and the temperature, one after the other.
        const ORDER: [u8; 4] = [27, 28, 29, 43];

        let mut index = 0usize;
        // The statistic on the panel, and when it was put there.
        let mut current: Option<u8> = None;
        let mut since_switch = std::time::Instant::now();
        // The last picture of every event, taken from the channel of the
        // GameSense server.
        let mut pictures: HashMap<u8, opengg::screen::ScreenBitmap> = HashMap::new();
        let mut fallback: Option<opengg::screen::ScreenBitmap> = None;
        // The enumeration of the HID devices takes seconds, and the picture of
        // the screener goes out with a single frame, so the list of the devices
        // is only built again when a write fails.
        let mut manager: Option<DeviceManager> = None;
        // The keyboards of the panel, opened once: opening a HID collection
        // takes seconds, and the keyboard is held open between the writes.
        let mut keyboards: Vec<(DeviceInfo, Box<dyn Keyboard>)> = Vec::new();
        let mut stale = true;
        // With no keyboard to write to (unplugged), the list is built again every few seconds: no write fails to
        // say it is stale, and a keyboard plugged in again must be found.
        let mut last_listed = Instant::now();
        // In the Off mode the screen was given back: nothing more is sent until the mode changes.
        let mut released = false;
        // An animation moves on at each step; the statistics are written again every `interval`.
        let mut tick = interval;
        loop {
            tokio::select! {
                _ = tokio::time::sleep(tick) => {}
                _ = server.display_changed() => {}
            }

            while let Ok((icon, picture)) = pictures_rx.try_recv() {
                match icon {
                    Some(icon) => {
                        pictures.insert(icon, picture);
                    }
                    None => fallback = Some(picture),
                }
            }

            // The order GG shows the events of its System Monitor in: CPU, GPU, RAM
            // and the temperature, one after the other. An event that the
            // machine does not report (no GPU, no temperature sensor) is not
            // shown, and the others keep the period.
            let available: Vec<u8> = ORDER.iter().copied().filter(|id| pictures.contains_key(id)).collect();
            let mut shown: Option<u8> = None;
            // An animation: the picture of this step, and a wake-up at the start of the next one.
            let animation = server.animation_frame();
            tick = animation.as_ref().map_or(interval, |(_, wait)| *wait);
            let control = if animation.is_some() {
                opengg::gamesense::DisplayControl::Monitor
            } else {
                server.display_control()
            };
            let standalone = matches!(control, opengg::gamesense::DisplayControl::Keyboard);
            if !standalone {
                released = false;
            } else if released {
                continue;
            }
            let picture = if standalone {
                None
            } else if let Some((frame, _)) = animation {
                Some(frame)
            } else if let Some(image) = control.picture() {
                Some(image)
            } else if let Some((icon, picture)) = control.pinned_picture(&pictures) {
                shown = Some(icon);
                Some(picture)
            } else if available.is_empty() {
                // An event without an icon of its own (a game of a third
                // party) has no place in the order: it is shown on its own.
                fallback.clone()
            } else {
                // The statistic on the panel changes every `switch_every`
                // seconds; in between, the picture of the same statistic is
                // written again with the figures of the moment.
                if since_switch.elapsed() >= switch_every {
                    since_switch = std::time::Instant::now();
                    index += 1;
                    current = Some(available[index % available.len()]);
                }
                // The statistic that is on the panel, or the first one there is
                // when the panel is still empty.
                let key = current.filter(|id| available.contains(id)).unwrap_or(available[0]);
                shown = Some(key);
                pictures.get(&key).cloned()
            };
            if picture.is_none() && !standalone {
                continue;
            }

            if keyboards.is_empty() && last_listed.elapsed() >= Duration::from_secs(3) {
                stale = true;
            }
            if manager.is_none() || stale {
                last_listed = Instant::now();
                match DeviceManager::new() {
                    Ok(fresh) => {
                        manager = Some(fresh);
                        // The list of the keyboards has to be built again.
                        stale = true;
                    }
                    Err(_) => continue,
                }
            }
            let Some(manager) = manager.as_mut() else {
                continue;
            };

            if stale {
                // The list of the keyboards is built again: the handles of the
                // previous round are dropped, and the ones that answer are
                // opened and kept open until a write fails.
                keyboards.clear();
                stale = false;
                let infos: Vec<DeviceInfo> = manager.keyboards().into_iter().cloned().collect();
                for info in infos {
                    match manager.open_keyboard(&info) {
                        Ok(keyboard) => keyboards.push((info, keyboard)),
                        Err(e) => {
                            tracing::debug!("the screen writer could not open {}: {e}", info.name);
                            stale = true;
                        }
                    }
                }
            }

            if standalone {
                // Give the screen back once, as GG does when it lets go of the keyboard. A keyboard that is
                // busy or fails is tried again on the next tick.
                released = true;
                for (info, keyboard) in keyboards.iter_mut() {
                    if !paints_screen(info, keyboard.as_ref()) {
                        continue;
                    }
                    match opengg::devices::keyboards::oled::release(keyboard.as_mut()).await {
                        Ok(()) => debug!("screen given back to {}", info.name),
                        Err(e) if e.is_busy() => {
                            released = false;
                            stale = true;
                        }
                        Err(e) => warn!("could not give the screen back to {}: {e}", info.name),
                    }
                }
                continue;
            }
            let Some(picture) = picture else {
                continue;
            };

            for (info, keyboard) in keyboards.iter_mut() {
                if !paints_screen(info, keyboard.as_ref()) {
                    continue;
                }
                // The picture of the screener goes out with the command `0x61`
                // and takes the whole panel. The picture of a profile goes out
                // with `0x65`, and the board paints its own status bar over the
                // top of it, which would hide the first line of the text.
                // Live telemetry must never fall back to rewriting/deploying a profile.
                let written = opengg::devices::keyboards::oled::show(keyboard.as_mut(), &picture).await;
                match written {
                    Ok(()) => {
                        debug!("screen updated on {} (event {})", info.name, shown.unwrap_or(0));
                        {
                            server.record_display_frame(opengg::gamesense::DisplayFrame {
                                bytes: picture.data().to_vec(),
                                icon: shown,
                                device: info.name.to_string(),
                                written_at_ms: std::time::SystemTime::now()
                                    .duration_since(std::time::UNIX_EPOCH)
                                    .unwrap_or_default()
                                    .as_millis() as u64,
                                max_age_ms: (interval.as_millis() as u64 * 3).max(5000),
                            });
                        }
                    }
                    // Busy: a read or write of the keyboard holds it for a moment; the next tick tries again.
                    Err(e) if e.is_busy() => {
                        tracing::debug!("screen update on {} waits: {e}", info.name);
                        stale = true;
                    }
                    Err(e) => {
                        warn!("screen update on {} failed: {e}", info.name);
                        stale = true;
                    }
                }
            }
        }
    });

    info!(
        "screen writer running every {}s, the statistic changes every {}s",
        config.stats.screen_interval_secs.max(1),
        config.stats.screen_switch_secs.max(1)
    );
}

/// Publish the system statistics as GameSense events, the way GG's System
/// Monitor engine app does.
fn start_stats_producer(config: &Config, server: Arc<GameSenseServer>) {
    if !config.stats.enabled {
        info!("System stats producer disabled in config");
        return;
    }

    let interval = Duration::from_secs(config.stats.poll_interval_secs.max(1));

    tokio::spawn(async move {
        opengg::stats::gamesense::register(&server);

        let collector = Arc::new(parking_lot::Mutex::new(opengg::stats::StatsCollector::new()));

        loop {
            tokio::time::sleep(interval).await;

            let worker = collector.clone();
            let stats = match tokio::task::spawn_blocking(move || worker.lock().snapshot()).await {
                Ok(stats) => stats,
                Err(e) => {
                    tracing::error!("System stats collection failed: {}", e);
                    continue;
                }
            };

            opengg::stats::gamesense::emit(&server, &stats);
        }
    });

    info!(
        "System stats producer running every {}s",
        config.stats.poll_interval_secs.max(1)
    );
}

async fn load_default_profile(config: &Config, daemon_state: Arc<RwLock<DaemonState>>) {
    if let Some(ref profile_name) = config.default_profile
        && let Ok(profile_manager) = ProfileManager::new().await
        && let Some(profile) = profile_manager.get(profile_name)
    {
        info!("Loading default profile: {}", profile.name);

        // Apply keyboard settings if present
        if let Some(ref keyboard_profile) = profile.keyboard {
            let keyboard_state = KeyboardState {
                effect: keyboard_profile.effect.clone(),
                brightness: keyboard_profile.brightness,
            };

            // Collect device info first to avoid borrow conflicts
            let device_infos: Vec<DeviceInfo> = {
                let mut state = daemon_state.write().await;
                let mut infos = Vec::new();

                for (_keyboard, controller, info) in state.keyboards.values_mut() {
                    controller.set_effect(keyboard_profile.effect.clone());
                    controller.set_brightness(keyboard_profile.brightness as f32 / 100.0);
                    infos.push(info.clone());
                    info!("Applied profile to keyboard: {}", info.name);
                }

                infos
            };

            // Update state store separately
            {
                let state = daemon_state.read().await;
                for info in device_infos {
                    let device_id = DeviceId::from(&info);
                    let _ = state.state_store.update_keyboard(device_id, keyboard_state.clone());
                }
            }
        }
    }
}

async fn run_animation_loop(
    daemon_state_anim: Arc<RwLock<DaemonState>>,
    mut rgb_requests: Option<tokio::sync::mpsc::UnboundedReceiver<Lighting>>,
) {
    // We only need the monitor inside the animation loop
    let mut performance_monitor = opengg::performance::PerformanceMonitor::new();

    // Start with base interval (50ms for compatibility, will be adapted)
    let mut interval = tokio::time::interval(Duration::from_millis(50));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    // Frame timing tracking
    let mut last_frame_start = Instant::now();
    let mut frames_processed = 0u64;
    // Whether the monitor said the last frame was a degraded one.
    let mut degraded_before = false;

    // Reusable buffer for RGB data to avoid allocations every frame
    // Stores (serial, colors) for each keyboard
    let mut frame_data_buffer: Vec<(String, Vec<Color>)> = Vec::new();
    // The frame that was painted last on every keyboard: a frame that did not
    // change is not painted again.
    let mut painted: HashMap<String, Vec<Color>> = HashMap::new();
    let mut per_key = HashMap::<DeviceId, opengg::rgb::PerKeyLighting>::new();
    let mut per_key_painted = HashMap::<DeviceId, Vec<(u8, Color)>>::new();

    loop {
        let frame_start = Instant::now();
        interval.tick().await;

        // What the window asked for: the daemon owns the lighting while it
        // runs, so the window tells it what to paint instead of painting over
        // it.
        if let Some(requests) = &mut rgb_requests {
            while let Ok(request) = requests.try_recv() {
                match request {
                    Lighting::Paint {
                        device,
                        effect,
                        brightness,
                    } => {
                        if let Some(keys) = per_key.get_mut(&device) {
                            keys.update(effect.clone(), brightness);
                        }
                        painted.clear();
                        apply_rgb_request(&daemon_state_anim, device, effect, brightness).await;
                    }
                    Lighting::PerKey { device, colors, reply } => {
                        let external = daemon_state_anim.read().await.external.of_device(&device);
                        let result = if external {
                            Err("Another program manages the lighting".to_string())
                        } else {
                            let mut state = daemon_state_anim.write().await;
                            if let Some((keyboard, controller, _)) = state
                                .keyboards
                                .values_mut()
                                .find(|(_, _, info)| DeviceId::from(info) == device)
                            {
                                let palette = colors
                                    .into_iter()
                                    .map(|(hid, rgb, x)| (hid, Color::new(rgb[0], rgb[1], rgb[2]), x))
                                    .collect();
                                let keys = opengg::rgb::PerKeyLighting::new(
                                    palette,
                                    controller.effect().clone(),
                                    (controller.brightness() * 100.0) as u8,
                                );
                                let frame = keys.frame();
                                let entries: Vec<_> = frame
                                    .iter()
                                    .map(|(hid, color)| (opengg::devices::key_mapping::KeyAddress::new(*hid), *color))
                                    .collect();
                                match keyboard.set_key_colors_direct(&entries).await {
                                    Ok(()) => {
                                        per_key_painted.insert(device.clone(), frame);
                                        per_key.insert(device, keys);
                                        Ok(())
                                    }
                                    Err(error) => Err(error.to_string()),
                                }
                            } else {
                                Err("Keyboard not found".to_string())
                            }
                        };
                        let _ = reply.send(result);
                    }
                    Lighting::ClearPerKey { device } => {
                        per_key.remove(&device);
                        per_key_painted.remove(&device);
                        painted.clear();
                    }
                    Lighting::External { device, external } => {
                        // The frames that were painted are forgotten: the
                        // lights are painted again when opengg takes them back.
                        painted.clear();
                        per_key_painted.remove(&device);
                        let mut state = daemon_state_anim.write().await;
                        state.external.set(&device, external);
                        if external {
                            info!(
                                "the lights of {:04x} are left to the program that manages them",
                                device.product_id
                            );
                        } else {
                            info!("opengg paints the lights of {:04x} again", device.product_id);
                        }
                    }
                }
            }
        }

        // Determine current effect complexity by examining active effects
        let current_complexity = {
            let state = daemon_state_anim.read().await;
            let mut max_complexity = opengg::performance::EffectComplexity::Simple;

            for (_, controller, _) in state.keyboards.values() {
                let effect = controller.effect();
                let effect_complexity = opengg::performance::calculate_effect_complexity(effect);
                if effect_complexity as u8 > max_complexity as u8 {
                    max_complexity = effect_complexity;
                }
            }
            max_complexity
        };

        // Update performance monitor with current complexity
        performance_monitor.set_effect_complexity(current_complexity);

        // Track frame timing from previous iteration
        if frames_processed > 0 {
            let frame_duration = frame_start.duration_since(last_frame_start);
            // Estimate computation time (we'll measure actual computation below)
            let computation_start = Instant::now();

            // Update memory usage periodically
            if frames_processed.is_multiple_of(60) {
                performance_monitor.update_memory_usage(opengg::performance::estimate_memory_usage());
            }

            // Record performance metrics
            let computation_time = computation_start.elapsed(); // Will be updated with actual time
            performance_monitor.record_frame_timing(frame_duration, computation_time);

            // Log performance summary periodically
            if frames_processed.is_multiple_of(300) {
                // Every 5 seconds at 60fps
                tracing::debug!("RGB Performance: {}", performance_monitor.performance_summary());
            }
        }

        // Split the work: read operations first, then write operations
        let (processed_count, overlays, _now) = {
            let mut guard = daemon_state_anim.write().await;
            let state = &mut *guard;

            // Clean up expired overlays while we have the lock
            let now = std::time::Instant::now();
            let has_expired = state.gamesense_overlays.iter().any(|(_, (_, expiry))| *expiry <= now);
            if has_expired {
                Arc::make_mut(&mut state.gamesense_overlays).retain(|_, (_, expiry)| *expiry > now);
            }

            // Collect data needed for RGB computation to minimize lock time
            // Reuse frame_data_buffer to avoid allocations
            let needed_capacity = state.keyboards.len();
            if frame_data_buffer.len() < needed_capacity {
                frame_data_buffer.resize(needed_capacity, (String::new(), Vec::new()));
            }

            let mut count = 0;
            for (serial, (_, controller, info)) in state.keyboards.iter_mut() {
                // Another program lights this keyboard: it is not painted.
                if per_key.contains_key(&DeviceId::from(&*info)) || state.external.of_info(info) {
                    continue;
                }
                // Safety check, though resize above ensures capacity
                if count >= frame_data_buffer.len() {
                    break;
                }

                let (buf_serial, buf_colors) = &mut frame_data_buffer[count];

                // Update serial (reusing String allocation)
                buf_serial.clear();
                buf_serial.push_str(serial);

                // Update colors (reusing Vec allocation)
                // controller.compute_colors() returns &[Color]
                let colors = controller.compute_colors();
                buf_colors.clear();
                buf_colors.extend_from_slice(colors);

                count += 1;
            }

            // Fast atomic clone of the Arc
            let overlays = Arc::clone(&state.gamesense_overlays);

            (count, overlays, now)
        };

        {
            for (device, keys) in &per_key {
                let frame = keys.frame();
                if per_key_painted.get(device) == Some(&frame) {
                    continue;
                }
                let mut state = daemon_state_anim.write().await;
                // Another program lights this keyboard: its per-key frame is not painted.
                if state.external.of_device(device) {
                    continue;
                }
                if let Some((keyboard, _, info)) = state
                    .keyboards
                    .values_mut()
                    .find(|(_, _, info)| DeviceId::from(info) == *device)
                {
                    let entries: Vec<_> = frame
                        .iter()
                        .map(|(hid, color)| (opengg::devices::key_mapping::KeyAddress::new(*hid), *color))
                        .collect();
                    match keyboard.set_key_colors_direct(&entries).await {
                        Ok(()) => {
                            per_key_painted.insert(device.clone(), frame);
                        }
                        Err(error) => tracing::warn!("Per-key animation failed for {}: {error}", info.name),
                    }
                }
            }
        }

        // Process RGB updates for each keyboard without holding the lock
        for (serial, colors) in frame_data_buffer.iter_mut().take(processed_count) {
            // Apply GameSense overlays using simple zone mapping
            if !overlays.is_empty() {
                let zone_count = colors.len();
                for (zone, (overlay_color, _)) in overlays.iter() {
                    match parse_zone_number(zone) {
                        None => {
                            // Apply to all zones
                            for c in colors.iter_mut() {
                                *c = *overlay_color;
                            }
                        }
                        Some(idx) if idx < zone_count => {
                            // Apply to specific zone
                            colors[idx] = *overlay_color;
                        }
                        Some(_) => {
                            // Index out of bounds, ignore
                        }
                    }
                }
            }

            // Apply colors to hardware without holding the global state lock across I/O
            // First, remove the keyboard entry from the map while holding the lock
            let keyboard_entry = {
                let mut state = daemon_state_anim.write().await;
                state.keyboards.remove_entry(serial.as_str())
            };

            if let Some((owned_serial, (mut keyboard, controller, other))) = keyboard_entry {
                // A frame that is the same as the one before it is not painted
                // again: a still effect would write the same colour thirty
                // times a second, and it would take the lights away from a
                // program that manages them (OpenRGB).
                if painted.get(&owned_serial) != Some(colors) {
                    tracing::debug!("the daemon paints {owned_serial}: {colors:?}");
                    match keyboard.set_zone_colors(colors).await {
                        Ok(()) => {
                            painted.insert(owned_serial.clone(), colors.clone());
                        }
                        // Busy: a read or write of the keyboard holds it for a moment. The frame is not
                        // marked painted, so the next frame paints it.
                        Err(e) if e.is_busy() => tracing::debug!("keyboard {serial} busy, painted later: {e}"),
                        Err(e) => {
                            tracing::warn!("Failed to update keyboard {}: {}", serial, e);
                            painted.insert(owned_serial.clone(), colors.clone());
                        }
                    }
                }

                // Reinsert the keyboard entry after the async operation completes
                let mut state = daemon_state_anim.write().await;
                state.keyboards.insert(owned_serial, (keyboard, controller, other));
            }
        }

        // Calculate optimal timing for next iteration
        let optimal_interval = performance_monitor.calculate_optimal_timing();

        // Update interval if it has changed significantly (>2ms difference)
        let current_interval_ms = interval.period().as_millis() as u64;
        let optimal_interval_ms = optimal_interval.as_millis() as u64;

        if optimal_interval_ms.abs_diff(current_interval_ms) > 2 {
            // Create new interval with optimal timing; `interval_at` so the rebuild does not tick at once (from upstream)
            interval = tokio::time::interval_at(tokio::time::Instant::now() + optimal_interval, optimal_interval);
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

            tracing::debug!(
                "Adapted RGB timing: {}ms -> {}ms (complexity: {:?})",
                current_interval_ms,
                optimal_interval_ms,
                current_complexity
            );
        }

        // Performance degradation detection and recovery.  The state is
        // remembered: the warning is for the start of the degradation, not for
        // every frame of it, and the interval is only rebuilt when the
        // degradation starts or ends.
        let degraded = performance_monitor.is_performance_degraded();
        if degraded != degraded_before {
            degraded_before = degraded;
            if degraded {
                tracing::warn!(
                    "RGB performance degraded, applying recovery measures: {}",
                    performance_monitor.performance_summary()
                );
            } else {
                tracing::info!("RGB performance is back to normal");
            }
        }
        if degraded {
            // Temporary graceful degradation - increase interval by 50%
            let degraded_interval = optimal_interval.mul_f32(1.5);
            if degraded_interval != interval.period() {
                interval = tokio::time::interval_at(tokio::time::Instant::now() + degraded_interval, degraded_interval);
                interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            }
        }

        last_frame_start = frame_start;
        frames_processed += 1;
    }
}

/// Paint what the window asked for on a keyboard.
///
/// The next daemon frame paints the requested effect at its requested brightness.
async fn apply_rgb_request(state: &Arc<RwLock<DaemonState>>, device: DeviceId, effect: Effect, brightness: u8) {
    let mut state = state.write().await;
    if state.external.of_device(&device) {
        return;
    }
    let mut painted = false;
    for (_, controller, info) in state.keyboards.values_mut() {
        if DeviceId::from(&*info) != device {
            continue;
        }
        if controller.effect() != &effect {
            controller.set_effect(effect.clone());
        }
        controller.set_brightness(brightness as f32 / 100.0);
        painted = true;
    }
    if painted {
        // The state store keeps what the window asked for: the daemon writes
        // it back when it stops.
        let _ = state.state_store.update_keyboard_effect(device.clone(), effect.clone());
        let _ = state.state_store.update_keyboard_brightness(device.clone(), brightness);
    }
}

async fn wait_for_shutdown() -> Result<()> {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};

        let mut sigterm = signal(SignalKind::terminate())?;
        let mut sigint = signal(SignalKind::interrupt())?;

        tokio::select! {
            _ = sigterm.recv() => {
                info!("Received SIGTERM, shutting down gracefully...");
            }
            _ = sigint.recv() => {
                info!("Received SIGINT, shutting down gracefully...");
            }
        }
    }

    #[cfg(not(unix))]
    {
        use tokio::signal;
        signal::ctrl_c().await?;
        info!("Received Ctrl+C, shutting down gracefully...");
    }

    Ok(())
}

async fn save_final_device_states(daemon_state: Arc<RwLock<DaemonState>>) {
    let state = daemon_state.read().await;

    let update_result = state.state_store.update_states_with(|states| {
        let mut changed = false;
        for (_keyboard, controller, info) in state.keyboards.values() {
            let brightness = (controller.brightness() * 100.0) as u8;
            let effect = controller.effect();

            // Find existing entry or create a new one. We only clone info to DeviceId if
            // we really need to insert a new entry, or if we find it easier to use the entry API.
            // Using loose match to avoid unnecessary DeviceId clones when possible.
            let device_id = DeviceId::from(info);
            let device_state = states.entry(device_id).or_default();

            if let Some(ref mut k_state) = device_state.keyboard {
                if k_state.brightness != brightness || &k_state.effect != effect {
                    k_state.brightness = brightness;
                    k_state.effect = effect.clone();
                    changed = true;
                }
            } else {
                device_state.keyboard = Some(KeyboardState {
                    effect: effect.clone(),
                    brightness,
                });
                changed = true;
            }
        }
        changed
    });

    if let Err(e) = update_result {
        warn!("Failed to batch update final states: {}", e);
    } else {
        debug!(
            "Successfully batched final states for {} device(s)",
            state.device_count()
        );
    }

    // Explicitly await the save operation to ensure data is persisted before shutdown.
    // This addresses the issue of the background task being aborted on drop.
    if let Err(e) = state.state_store.save().await {
        warn!("Failed to persist final states to disk: {}", e);
    } else {
        info!(
            "Successfully persisted final states for {} device(s)",
            state.device_count()
        );
    }
}
