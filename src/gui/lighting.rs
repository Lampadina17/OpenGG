//! The lighting of the keyboard: the state, the effect and the calls.
//!
//! The window is a web page now, so this module holds no drawing: it holds
//! what the page asks for (the effect, the colour, the brightness) and the
//! calls that reach the keyboard.  The HID writes block, so they run on a
//! thread of their own, with a runtime of their own, and the window stays
//! alive while they happen.

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::device_state::{DeviceId, Lighting};
use crate::devices::keyboards::Keyboard;
use crate::devices::{DeviceManager, DeviceType};
use crate::rgb::{Color, Effect, RgbController, WaveDirection};
use crate::{Error, Result};

/// How often an animation paints a frame.
const FRAME: Duration = Duration::from_millis(50);

/// The fastest an effect moves, in cycles per second.
pub const MAX_SPEED: f32 = 1.0;

/// The effect the window holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EffectChoice {
    /// One colour, still.
    Static,
    /// The colour fades in and out.
    Breathing,
    /// The colour walks the spectrum.
    Spectrum,
    /// A wave of colours.
    Wave,
    /// A wave moving right to left.
    WaveReverse,
    /// A wave moving from the centre outwards.
    WaveCenter,
    /// A gradient between two colours.
    Gradient,
    /// The lighting off.
    Off,
}

impl EffectChoice {
    /// Every effect, in the order the window shows them.
    pub const ALL: [EffectChoice; 8] = [
        Self::Static,
        Self::Breathing,
        Self::Spectrum,
        Self::Wave,
        Self::WaveReverse,
        Self::WaveCenter,
        Self::Gradient,
        Self::Off,
    ];

    /// The name of the effect, as the window shows it.
    pub fn label(self) -> &'static str {
        match self {
            Self::Static => "Static",
            Self::Breathing => "Breathing",
            Self::Spectrum => "Spectrum",
            Self::Wave => "Wave",
            Self::WaveReverse => "Reverse wave",
            Self::WaveCenter => "Center wave",
            Self::Gradient => "Gradient",
            Self::Off => "Off",
        }
    }

    /// The effect the engine runs for the choice.
    pub fn effect(self, color: Color, second: Color, speed: f32) -> Effect {
        match self {
            Self::Static => Effect::Static { color },
            Self::Breathing => Effect::Breathing { color, speed },
            Self::Spectrum => Effect::Spectrum { speed },
            Self::Wave => Effect::Wave {
                colors: vec![color, second],
                speed,
                direction: WaveDirection::LeftToRight,
            },
            Self::WaveReverse => Effect::Wave {
                colors: vec![color, second],
                speed,
                direction: WaveDirection::RightToLeft,
            },
            Self::WaveCenter => Effect::Wave {
                colors: vec![color, second],
                speed,
                direction: WaveDirection::CenterOut,
            },
            Self::Gradient => Effect::Gradient {
                start: color,
                end: second,
            },
            Self::Off => Effect::Off,
        }
    }

    /// Whether the effect moves.
    pub fn animated(self) -> bool {
        !matches!(self, Self::Static | Self::Gradient | Self::Off)
    }
}

/// What the window asks the keyboard to do.
#[derive(Debug)]
pub enum LightingOp {
    /// Paint the whole board in one colour.
    Color(Color),
    /// Set the brightness, in percent.
    Brightness(u8),
    /// Turn the lighting off.
    Off,
    /// Run an animated effect.
    Animate(Effect),
    /// Stop the animation.
    Stop,
    /// Leave the per-key editor without writing a frame.
    ClearPerKey,
    /// [EXPERIMENTAL] Apply a per-key frame in the lighting worker.
    PerKey(
        Vec<(u8, [u8; 3], f32)>,
        tokio::sync::oneshot::Sender<std::result::Result<(), String>>,
    ),
}

impl LightingOp {
    /// Run the call on the keyboard.
    async fn apply(self, keyboard: &mut dyn Keyboard) -> Result<()> {
        match self {
            Self::Color(color) => {
                keyboard.set_color(color).await?;
                keyboard.apply().await
            }
            Self::Brightness(level) => keyboard.set_brightness(level).await,
            Self::Off => {
                keyboard.set_color(Color::BLACK).await?;
                keyboard.apply().await
            }
            Self::Animate(_) | Self::Stop | Self::ClearPerKey | Self::PerKey(_, _) => Ok(()),
        }
    }
}

/// The keyboard the window drives.
///
/// One handle for the whole run: the HID collection is opened once.
pub struct KeyboardHandle {
    name: String,
    device: Mutex<Box<dyn Keyboard>>,
    /// Which keyboard it is, for the daemon.
    device_id: DeviceId,
    /// How many zones it paints.
    zone_count: usize,
    per_key_editor: bool,
    /// Its USB product ID.
    product_id: u16,
    /// Its key in `[devices]` of config.toml: where its own settings are kept.
    key: String,
}

impl KeyboardHandle {
    /// The name of the keyboard.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Which keyboard it is.
    pub fn device_id(&self) -> &DeviceId {
        &self.device_id
    }

    /// How many zones the keyboard paints.
    pub fn zone_count(&self) -> usize {
        self.zone_count
    }

    pub fn per_key_editor(&self) -> bool {
        self.per_key_editor
    }

    /// The USB product ID of the keyboard.
    pub fn product_id(&self) -> u16 {
        self.product_id
    }

    /// Its key in `[devices]` of config.toml.
    pub fn key(&self) -> &str {
        &self.key
    }
}

/// The lighting of the keyboard, and the thread that talks to it.
pub struct LightingPanel {
    /// The keyboard, when there is one.
    pub keyboard: Option<Arc<KeyboardHandle>>,
    /// The requests to the worker thread.
    requests: Option<Sender<LightingOp>>,
    /// The answers of the worker thread.
    answers: Receiver<String>,
    /// The answer of the last call.
    last: Option<String>,
    /// The daemon that owns the lighting, when it runs behind the window.
    daemon: Option<tokio::sync::mpsc::UnboundedSender<Lighting>>,
    /// The engine of the preview: the same one that paints the keyboard.
    preview: Option<RgbController>,
    /// The effect the window holds.
    pub choice: EffectChoice,
    /// The colour of the static, breathing and wave effects.
    pub color: Color,
    /// The second colour of the wave and gradient effects.
    pub second: Color,
    /// The speed of the animated effects, in cycles per second.
    pub speed: f32,
    /// The brightness, in percent.
    pub brightness: u8,
    /// Whether an animation is running.
    pub animating: bool,
}

/// Where a per-key frame can be sent.
pub struct PerKeyTarget {
    /// The keyboard the frame is for.
    pub keyboard: Option<Arc<KeyboardHandle>>,
    /// The daemon that owns the lighting, when it runs behind the window.
    pub daemon: Option<tokio::sync::mpsc::UnboundedSender<Lighting>>,
    /// The worker of the window, when the window paints the keyboard itself.
    pub worker: Option<Sender<LightingOp>>,
}

impl LightingPanel {
    /// Where a per-key frame can be sent.
    pub fn per_key_target(&self) -> PerKeyTarget {
        PerKeyTarget {
            keyboard: self.keyboard.clone(),
            daemon: self.daemon.clone(),
            worker: self.requests.clone(),
        }
    }

    /// Open a keyboard for the window: the one with `product_id`, or the first one when it is `None` or gone.
    ///
    /// `daemon` is the daemon that owns the lighting while it runs: the window
    /// then tells it what to paint instead of painting over it.
    ///
    /// `None` leaves the panel empty: a machine with no keyboard has nothing
    /// to light.
    pub fn open(
        manager: &DeviceManager,
        daemon: Option<tokio::sync::mpsc::UnboundedSender<Lighting>>,
        product_id: Option<u16>,
    ) -> Self {
        let panel = Self::empty(daemon);
        let Some(handle) = open_keyboard(manager, product_id).map(Arc::new) else {
            return panel;
        };

        let (requests, incoming) = channel::<LightingOp>();
        let (outgoing, answers) = channel::<String>();
        let worker = Arc::clone(&handle);
        std::thread::Builder::new()
            .name("opengg-live-lighting".to_string())
            .spawn(move || {
                // The HID writes block and the calls are async, so the thread
                // needs a runtime of its own.
                let Ok(runtime) = super::blocking::current_runtime() else {
                    return;
                };
                paint(worker, incoming, outgoing, runtime);
            })
            .ok();

        // The preview runs the same engine, on the zones of the same keyboard.
        let preview = RgbController::new(handle.zone_count());

        Self {
            keyboard: Some(handle),
            requests: Some(requests),
            answers,
            preview: Some(preview),
            ..panel
        }
    }

    /// Initial state without opening hardware.
    pub(super) fn empty(daemon: Option<tokio::sync::mpsc::UnboundedSender<Lighting>>) -> Self {
        Self {
            keyboard: None,
            requests: None,
            answers: channel().1,
            last: None,
            daemon,
            preview: None,
            choice: EffectChoice::Static,
            color: Color::WHITE,
            second: Color::new(0, 0, 255),
            speed: 0.5,
            brightness: 100,
            animating: false,
        }
    }

    /// The `[devices]` key of the keyboard the window drives.
    pub fn device_key(&self) -> Option<&str> {
        self.keyboard.as_ref().map(|handle| handle.key())
    }

    /// Take back what the window last painted on this keyboard. Nothing is sent: the keyboard (or the daemon)
    /// already shows it.
    pub fn restore(&mut self, saved: &crate::config::WindowLighting) {
        if let Ok(choice) = serde_json::from_value::<EffectChoice>(serde_json::Value::String(saved.effect.clone())) {
            self.choice = choice;
        }
        self.color = Color::new(saved.color[0], saved.color[1], saved.color[2]);
        self.second = Color::new(saved.second[0], saved.second[1], saved.second[2]);
        if saved.speed.is_finite() {
            self.speed = saved.speed.clamp(0.05, MAX_SPEED);
        }
        self.brightness = saved.brightness.min(100);
    }

    /// What the window holds now, to keep for this keyboard.
    pub fn saved(&self) -> crate::config::WindowLighting {
        let effect = serde_json::to_value(self.choice)
            .ok()
            .and_then(|value| value.as_str().map(str::to_string))
            .unwrap_or_else(|| "static".to_string());
        crate::config::WindowLighting {
            effect,
            color: [self.color.r, self.color.g, self.color.b],
            second: [self.second.r, self.second.g, self.second.b],
            speed: self.speed,
            brightness: self.brightness,
        }
    }

    /// Whether a keyboard is there to light.
    pub fn is_open(&self) -> bool {
        self.keyboard.is_some()
    }

    /// The name of the keyboard the window drives.
    pub fn keyboard_name(&self) -> Option<&str> {
        self.keyboard.as_ref().map(|handle| handle.name())
    }

    /// Ask for a lighting call.
    pub fn send(&self, op: LightingOp) {
        if let Some(requests) = &self.requests {
            let _ = requests.send(op);
        }
    }

    /// Resume whole-board lighting rather than recolouring a previous key selection.
    pub fn clear_per_key(&self) {
        if let Some(daemon) = &self.daemon {
            if let Some(handle) = &self.keyboard {
                let _ = daemon.send(Lighting::ClearPerKey {
                    device: handle.device_id().clone(),
                });
            }
        } else {
            self.send(LightingOp::ClearPerKey);
        }
    }

    /// The answer of the last call, if there is one.
    pub fn poll(&mut self) -> Option<String> {
        let answer = self.answers.try_recv().ok();
        if answer.is_some() {
            self.last = answer.clone();
        }
        answer
    }

    /// What the last call said, if it said anything.
    pub fn last_message(&self) -> Option<&str> {
        self.last.as_deref()
    }

    /// The effect the window holds, as the engine holds it.
    pub fn effect(&self) -> Effect {
        match self.choice {
            EffectChoice::Static => Effect::Static { color: self.color },
            EffectChoice::Off => Effect::Off,
            animated => animated.effect(self.color, self.second, self.speed),
        }
    }

    /// Paint the keyboard with what the window holds.
    ///
    /// The daemon owns the lighting while it runs behind the window: the
    /// window then tells the daemon what to paint.  Without a daemon, the
    /// window paints the keyboard itself.
    pub fn apply(&mut self, effect: Effect, brightness: u8) {
        self.brightness = brightness;
        let still = matches!(effect, Effect::Static { .. } | Effect::Off);
        if let Some(daemon) = &self.daemon
            && let Some(handle) = &self.keyboard
        {
            let _ = daemon.send(Lighting::Paint {
                device: handle.device_id().clone(),
                effect,
                brightness,
            });
            self.last = Some("asked of the daemon".to_string());
            self.animating = !still;
            return;
        }
        self.send(LightingOp::Brightness(brightness));
        match effect {
            Effect::Static { color } => self.send(LightingOp::Color(color)),
            Effect::Off => self.send(LightingOp::Off),
            animated => self.send(LightingOp::Animate(animated)),
        }
        self.animating = !still;
    }

    /// The colours the effect paints right now, for the preview.
    ///
    /// The engine is the one that paints the keyboard, so the window and the
    /// board always agree.
    pub fn preview_colors(&mut self) -> Vec<Color> {
        let effect = self.effect();
        let Some(preview) = self.preview.as_mut() else {
            return Vec::new();
        };
        if preview.effect() != &effect {
            preview.set_effect(effect);
        }
        preview.set_brightness(f32::from(self.brightness) / 100.0);
        preview.compute_colors().to_vec()
    }
}

/// [EXPERIMENTAL] Send one explicitly requested per-key frame, never a saved profile.
pub async fn apply_per_key(
    handle: Arc<KeyboardHandle>,
    daemon: Option<tokio::sync::mpsc::UnboundedSender<Lighting>>,
    worker: Option<Sender<LightingOp>>,
    colors: Vec<(u8, [u8; 3], f32)>,
) -> std::result::Result<(), String> {
    if !handle.per_key_editor || colors.is_empty() {
        return Err("Per-key editing is not available for this device".to_string());
    }
    if let Some(daemon) = daemon {
        let (reply, response) = tokio::sync::oneshot::channel();
        daemon
            .send(Lighting::PerKey {
                device: handle.device_id.clone(),
                colors,
                reply,
            })
            .map_err(|_| "Lighting daemon is unavailable".to_string())?;
        return response
            .await
            .map_err(|_| "Lighting daemon did not reply".to_string())?;
    }
    let (reply, response) = tokio::sync::oneshot::channel();
    worker
        .ok_or_else(|| "Lighting worker is unavailable".to_string())?
        .send(LightingOp::PerKey(colors, reply))
        .map_err(|_| "Lighting worker is unavailable".to_string())?;
    response
        .await
        .map_err(|_| "Lighting worker did not reply".to_string())?
}

/// Paint the frames of the animation and run the one-shot calls.
///
/// The thread ticks: it waits for a call for the length of a frame, and
/// paints a frame of the animation when one is running.
fn paint(
    handle: Arc<KeyboardHandle>,
    incoming: Receiver<LightingOp>,
    outgoing: Sender<String>,
    runtime: tokio::runtime::Runtime,
) {
    let mut controller: Option<RgbController> = None;
    let mut last_brightness = None;
    let mut key_lighting: Option<crate::rgb::PerKeyLighting> = None;
    let mut last_key_frame = Vec::new();
    let mut current_effect = Effect::Static { color: Color::WHITE };

    loop {
        let op = match incoming.recv_timeout(FRAME) {
            Ok(op) => Some(op),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => break,
        };

        if let Some(op) = op {
            match op {
                LightingOp::Animate(effect) => {
                    current_effect = effect.clone();
                    if let Some(keys) = key_lighting.as_mut() {
                        keys.update(effect, 100);
                        continue;
                    }
                    if let Some(engine) = controller.as_mut() {
                        if engine.effect() != &effect {
                            engine.set_effect(effect);
                        }
                    } else {
                        let mut fresh = RgbController::new(handle.zone_count());
                        fresh.set_effect(effect);
                        controller = Some(fresh);
                    }
                }
                LightingOp::ClearPerKey => {
                    controller = None;
                    key_lighting = None;
                    last_key_frame.clear();
                }
                LightingOp::Stop => {
                    controller = None;
                    key_lighting = None;
                }
                LightingOp::PerKey(colors, reply) => {
                    let palette = colors
                        .into_iter()
                        .map(|(hid, rgb, x)| (hid, Color::new(rgb[0], rgb[1], rgb[2]), x))
                        .collect();
                    let keys = crate::rgb::PerKeyLighting::new(palette, current_effect.clone(), 100);
                    let frame = keys.frame();
                    let entries: Vec<_> = frame
                        .iter()
                        .map(|(hid, color)| (crate::devices::key_mapping::KeyAddress::new(*hid), *color))
                        .collect();
                    let result = match handle.device.lock() {
                        Ok(mut device) => runtime
                            .block_on(device.set_key_colors_direct(&entries))
                            .map_err(|e| e.to_string()),
                        Err(_) => Err("Keyboard is unavailable".to_string()),
                    };
                    if result.is_ok() {
                        controller = None;
                        key_lighting = Some(keys);
                        last_key_frame = frame;
                    }
                    let _ = reply.send(result);
                }
                LightingOp::Brightness(level) => {
                    if last_brightness != Some(level) {
                        let outcome = match handle.device.lock() {
                            Ok(mut device) => runtime.block_on(device.set_brightness(level)),
                            Err(_) => break,
                        };
                        match outcome {
                            Ok(()) => last_brightness = Some(level),
                            Err(e) => {
                                let _ = outgoing.send(format!("Brightness failed: {e}"));
                            }
                        }
                    }
                }
                LightingOp::Color(color) if key_lighting.is_some() => {
                    current_effect = Effect::Static { color };
                    if let Some(keys) = key_lighting.as_mut() {
                        keys.update(current_effect.clone(), 100);
                    }
                }
                LightingOp::Off if key_lighting.is_some() => {
                    current_effect = Effect::Off;
                    if let Some(keys) = key_lighting.as_mut() {
                        keys.update(current_effect.clone(), 100);
                    }
                }
                one_shot => {
                    current_effect = match &one_shot {
                        LightingOp::Color(color) => Effect::Static { color: *color },
                        LightingOp::Off => Effect::Off,
                        _ => current_effect,
                    };
                    controller = None;
                    let label = format!("{one_shot:?}");
                    let outcome = {
                        let mut device = match handle.device.lock() {
                            Ok(device) => device,
                            Err(_) => break,
                        };
                        runtime.block_on(one_shot.apply(device.as_mut()))
                    };
                    let _ = outgoing.send(match outcome {
                        Ok(()) => format!("{label} sent"),
                        Err(e) => format!("{label} failed: {e}"),
                    });
                }
            }
        }

        if let Some(keys) = key_lighting.as_ref() {
            let frame = keys.frame();
            if frame != last_key_frame {
                let entries: Vec<_> = frame
                    .iter()
                    .map(|(hid, color)| (crate::devices::key_mapping::KeyAddress::new(*hid), *color))
                    .collect();
                let result = match handle.device.lock() {
                    Ok(mut device) => runtime.block_on(device.set_key_colors_direct(&entries)),
                    Err(_) => break,
                };
                match result {
                    Ok(()) => last_key_frame = frame,
                    Err(error) => {
                        let _ = outgoing.send(format!("Per-key animation stopped: {error}"));
                        key_lighting = None;
                    }
                }
            }
            continue;
        }

        let Some(engine) = controller.as_mut() else {
            continue;
        };
        let colors = engine.compute_colors().to_vec();
        let outcome = {
            let mut device = match handle.device.lock() {
                Ok(device) => device,
                Err(_) => break,
            };
            runtime.block_on(async {
                device.set_zone_colors(&colors).await?;
                device.apply().await
            })
        };
        if let Err(e) = outcome {
            let _ = outgoing.send(format!("the animation stopped: {e}"));
            controller = None;
        }
    }
}

/// Open the keyboard with `product_id` for the window, or the first one when it is `None` or not connected;
/// `None` leaves the panel empty.
pub fn open_keyboard(manager: &DeviceManager, product_id: Option<u16>) -> Option<KeyboardHandle> {
    let chosen = product_id.and_then(|pid| {
        manager
            .devices_by_type(DeviceType::Keyboard)
            .into_iter()
            .find(|info| info.product_id == pid && !crate::devices::is_detect_only(info.product_id))
    });
    let info = chosen.or_else(|| manager.first_device_of_type(DeviceType::Keyboard))?;
    let mut device = match manager.open_keyboard(info) {
        Ok(device) => device,
        Err(e) => {
            tracing::warn!("the RGB panel is not available, could not open {}: {e}", info.name);
            return None;
        }
    };
    if let Err(e) = device.initialize() {
        tracing::warn!(
            "the RGB panel is not available, could not initialise {}: {e}",
            info.name
        );
        return None;
    }
    let zone_count = device.lighting_zone_count();
    Some(KeyboardHandle {
        name: info.name.to_string(),
        device: Mutex::new(device),
        device_id: DeviceId::from(info),
        zone_count,
        per_key_editor: info.product_id == crate::devices::product_ids::APEX_PRO_2024,
        product_id: info.product_id,
        key: crate::config::device_key(info.vendor_id, info.product_id, info.serial_number.as_deref()),
    })
}

/// The error of a lighting call, in words.
pub fn error_text(error: &Error) -> String {
    error.to_string()
}
