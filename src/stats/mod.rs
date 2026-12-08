//! System statistics: CPU, memory, GPU and temperature.
//!
//! SteelSeries GG ships this as the "System Monitor" engine app
//! (`apps/engine/engineApps/system-stats`): a .NET front end that reads the
//! sensors through LibreHardwareMonitor plus a Go helper (`SysStatsGo.dll`)
//! that fills in the memory figures and pushes the result to the engine as
//! GameSense events.
//!
//! The event names, the display lines and the poll cadence below follow that
//! implementation, so a game or an overlay can bind the same events:
//!
//! | Event | Lines |
//! |-------|-------|
//! | `UPDATE-CPU-STATS` | title, percent, data |
//! | `UPDATE-GPU-STATS` | title, percent, data |
//! | `UPDATE-RAM-STATS` | title, percent, data |
//! | `UPDATE-TEMP-STATS` | title, celsiusCPU, celsiusGPU |

pub mod gamesense;
pub mod gpu;

#[cfg(any(target_os = "windows", test))]
mod libre;

#[cfg(target_os = "linux")]
pub mod hwmon;

use chrono::{DateTime, Utc};
use serde::Serialize;
use sysinfo::System;

pub use gpu::{GpuStats, GpuVendor};

/// GameSense event names GG uses for the system monitor.
pub const EVENT_CPU: &str = "UPDATE-CPU-STATS";
pub const EVENT_GPU: &str = "UPDATE-GPU-STATS";
pub const EVENT_RAM: &str = "UPDATE-RAM-STATS";
pub const EVENT_TEMP: &str = "UPDATE-TEMP-STATS";

/// Pseudo game GG registers for the system monitor (`STATS` / "System Monitor").
pub const STATS_GAME: &str = "STATS";
/// Display name of the `STATS` pseudo game.
pub const STATS_GAME_DISPLAY_NAME: &str = "System Monitor";

/// How often the machine is sampled, in seconds.
///
/// GG's own System Monitor samples every two seconds (its `pollrate` app
/// setting). opengg samples every second, so that the figures on the panel move
/// at the pace of the refresh of the screen.
pub const DEFAULT_POLL_INTERVAL_SECS: u64 = 1;

/// CPU sample.
#[derive(Clone, Debug, Default, Serialize)]
pub struct CpuStats {
    /// Brand string as reported by the platform.
    pub brand: String,
    /// Number of logical cores.
    pub core_count: usize,
    /// Total load in percent.
    pub usage_percent: f32,
    /// Load of every logical core, in percent.
    pub per_core_usage_percent: Vec<f32>,
    /// Current clock in MHz, when the platform reports it.
    pub frequency_mhz: Option<u64>,
    /// Package temperature in degrees Celsius, when a sensor exposes it.
    pub temperature_c: Option<f32>,
}

/// Memory sample.
#[derive(Clone, Debug, Default, Serialize)]
pub struct MemoryStats {
    /// Installed memory in bytes.
    pub total_bytes: u64,
    /// Memory in use in bytes.
    pub used_bytes: u64,
    /// Memory still available in bytes.
    pub available_bytes: u64,
    /// Share of the memory in use, in percent.
    pub usage_percent: f32,
}

/// A full sample of the machine state.
#[derive(Clone, Debug, Serialize)]
pub struct SystemStats {
    /// When the sample was taken.
    pub timestamp: DateTime<Utc>,
    /// CPU figures.
    pub cpu: CpuStats,
    /// Memory figures.
    pub memory: MemoryStats,
    /// GPU figures, when a source answers.
    pub gpu: Option<GpuStats>,
}

/// One system stats event, shaped like the GameSense events GG sends.
#[derive(Clone, Debug)]
pub struct StatsEvent {
    /// Event name, one of the `UPDATE-*-STATS` constants.
    pub event: &'static str,
    /// Frame key and text pairs, in display order.
    pub frame: Vec<(String, String)>,
    /// Numeric value carried by the event.
    pub value: i32,
}

impl SystemStats {
    /// The four events GG publishes for a sample.
    ///
    /// The temperature event is only produced when at least one sensor reports a
    /// temperature, the GPU event only when a GPU source answers.
    ///
    /// The frames are the ones GG's System Monitor sends (captured from the
    /// engine on 2026-10-26): the percentage and the clock carry one decimal in
    /// the locale of the machine, the temperatures carry one decimal with a dot,
    /// and every event carries the value `0`.
    pub fn events(&self) -> Vec<StatsEvent> {
        let mut events = Vec::with_capacity(4);

        events.push(StatsEvent {
            event: EVENT_CPU,
            frame: vec![
                ("title".to_string(), "CPU".to_string()),
                ("percent".to_string(), percent(self.cpu.usage_percent)),
                ("data".to_string(), self.cpu.clock_label()),
            ],
            value: 0,
        });

        if let Some(gpu) = &self.gpu {
            events.push(StatsEvent {
                event: EVENT_GPU,
                frame: vec![
                    ("title".to_string(), "GPU".to_string()),
                    (
                        "percent".to_string(),
                        gpu.usage_percent.map(percent).unwrap_or_else(|| "N/A".to_string()),
                    ),
                    ("data".to_string(), gpu.clock_label()),
                ],
                value: 0,
            });
        }

        events.push(StatsEvent {
            event: EVENT_RAM,
            frame: vec![
                ("title".to_string(), "RAM".to_string()),
                ("percent".to_string(), percent(self.memory.usage_percent)),
                ("data".to_string(), self.memory.usage_label()),
            ],
            value: 0,
        });

        if self.cpu.temperature_c.is_some() || self.gpu.as_ref().and_then(|g| g.temperature_c).is_some() {
            events.push(StatsEvent {
                event: EVENT_TEMP,
                frame: vec![
                    ("title".to_string(), "TEMP.".to_string()),
                    (
                        "celsiusCPU".to_string(),
                        temperature_label("CPU", self.cpu.temperature_c),
                    ),
                    (
                        "celsiusGPU".to_string(),
                        temperature_label("GPU", self.gpu.as_ref().and_then(|g| g.temperature_c)),
                    ),
                ],
                value: 0,
            });
        }

        events
    }
}

/// A percentage as GG writes it: one decimal, the separator of the locale.
fn percent(value: f32) -> String {
    let text = format!("{value:.1}");
    let text = text.strip_suffix(".0").map(str::to_string).unwrap_or(text);
    format!("{}%", text.replace('.', decimal_separator()))
}

/// The decimal separator of the locale of the machine.
///
/// GG writes the numbers of its monitor in the culture of the system. The
/// closest of that on Linux is the numeric locale of the environment.
pub(crate) fn decimal_separator() -> &'static str {
    for name in ["LC_NUMERIC", "LC_ALL", "LANG"] {
        if let Ok(value) = std::env::var(name)
            && !value.is_empty()
        {
            return if value.contains("de")
                || value.contains("it")
                || value.contains("fr")
                || value.contains("es")
                || value.contains("pt")
                || value.contains("nl")
                || value.contains("ru")
                || value.contains("pl")
                || value.contains("tr")
                || value.contains("id")
            {
                ","
            } else {
                "."
            };
        }
    }
    "."
}

/// A temperature as GG writes it: one decimal with a dot, the name of the
/// sensor in front ("CPU: 59.4°C"). A missing sensor keeps its name and says
/// `N/A`: the panel must never show a number that was not measured, and it must
/// not quietly hide the sensor either.
fn temperature_label(sensor: &str, celsius: Option<f32>) -> String {
    match celsius {
        Some(celsius) => format!("{sensor}: {celsius:.1}°C"),
        None => format!("{sensor}: N/A"),
    }
}

impl CpuStats {
    /// Clock as GG shows it: gigahertz with one decimal, the separator of the
    /// locale, and no decimal when the clock is a whole number ("4 GHz").
    fn clock_label(&self) -> String {
        match self.frequency_mhz {
            Some(mhz) if mhz > 0 => gigahertz(mhz),
            _ => String::new(),
        }
    }
}

/// A clock as GG writes it: gigahertz with one decimal, the separator of the
/// locale, and no decimal when the clock is a whole number ("4 GHz").
fn gigahertz(megahertz: u64) -> String {
    let text = format!("{:.1}", megahertz as f64 / 1000.0);
    let text = text.strip_suffix(".0").map(str::to_string).unwrap_or(text);
    format!("{} GHz", text.replace('.', decimal_separator()))
}

impl MemoryStats {
    /// Used and total memory as GG shows them, in gigabytes.
    ///
    /// The line has to fit the panel: the icon takes 32 pixels and the font
    /// eight per character, so a line of the screen holds twelve characters.
    fn usage_label(&self) -> String {
        let gib = 1024.0 * 1024.0 * 1024.0;
        format!(
            "{:.1}/{:.1}GB",
            self.used_bytes as f64 / gib,
            self.total_bytes as f64 / gib
        )
    }
}

impl GpuStats {
    /// Core clock as GG shows it; fall back to measured GPU memory when the
    /// platform exposes no clock, rather than fabricating a frequency.
    fn clock_label(&self) -> String {
        match self.clock_mhz {
            Some(mhz) if mhz > 0 => gigahertz(mhz),
            _ => self
                .memory_used_bytes
                .zip(self.memory_total_bytes)
                .filter(|(_, total)| *total > 0)
                .map(|(used, total)| {
                    let gib = 1024.0 * 1024.0 * 1024.0;
                    format!("{:.1}/{:.1}GB", used as f64 / gib, total as f64 / gib)
                })
                .unwrap_or_default(),
        }
    }
}

/// Collects the samples.
///
/// The CPU load is a delta between two refreshes, so the first snapshot after
/// [`StatsCollector::new`] is only accurate once the caller waited for
/// [`sysinfo::MINIMUM_CPU_UPDATE_INTERVAL`].
pub struct StatsCollector {
    /// `None` when sysinfo cannot start on this system: CPU and memory then read as zero.
    system: Option<System>,
    gpu: gpu::GpuProbe,
    #[cfg(target_os = "windows")]
    cpu_temperature: libre::CpuProbe,
}

impl StatsCollector {
    /// Build a collector and prime the CPU baseline.
    pub fn new() -> Self {
        let system = match System::new() {
            Ok(mut system) => {
                system.refresh_cpu_all();
                Some(system)
            }
            Err(error) => {
                tracing::warn!("system statistics unavailable: {error}");
                None
            }
        };

        Self {
            system,
            gpu: gpu::GpuProbe::detect(),
            #[cfg(target_os = "windows")]
            cpu_temperature: libre::CpuProbe::new(),
        }
    }

    /// Take a sample.
    pub fn snapshot(&mut self) -> SystemStats {
        self.snapshot_for_gpu(None)
    }

    /// A GUI-selected GPU is sampled without changing any device or driver settings.
    pub fn snapshot_for_gpu(&mut self, adapter: Option<&str>) -> SystemStats {
        let temperature_c = self.cpu_temperature();
        let Some(system) = self.system.as_mut() else {
            return SystemStats {
                timestamp: Utc::now(),
                cpu: CpuStats {
                    temperature_c,
                    ..CpuStats::default()
                },
                memory: MemoryStats::default(),
                gpu: self.gpu.sample_selected(adapter),
            };
        };
        system.refresh_cpu_usage();
        system.refresh_memory();

        let cpus = system.cpus();
        let cpu = CpuStats {
            brand: cpus.first().map(|cpu| cpu.brand().to_string()).unwrap_or_default(),
            core_count: cpus.len(),
            usage_percent: system.global_cpu_usage(),
            per_core_usage_percent: cpus.iter().map(|cpu| cpu.usage()).collect(),
            frequency_mhz: cpus.first().map(|cpu| cpu.frequency()).filter(|mhz| *mhz > 0),
            temperature_c,
        };

        let total_bytes = system.total_memory();
        let used_bytes = system.used_memory();
        let memory = MemoryStats {
            total_bytes,
            used_bytes,
            available_bytes: system.available_memory(),
            usage_percent: if total_bytes > 0 {
                used_bytes as f32 / total_bytes as f32 * 100.0
            } else {
                0.0
            },
        };

        SystemStats {
            timestamp: Utc::now(),
            cpu,
            memory,
            gpu: self.gpu.sample_selected(adapter),
        }
    }

    /// Whether a GPU source is available.
    pub fn has_gpu_source(&self) -> bool {
        self.gpu.is_available()
    }

    pub fn gpu_adapters(&self) -> Vec<gpu::GpuAdapter> {
        self.gpu.adapters()
    }

    /// CPU package temperature, where the platform exposes one.
    fn cpu_temperature(&mut self) -> Option<f32> {
        #[cfg(target_os = "linux")]
        {
            hwmon::cpu_temperature_c()
        }
        #[cfg(target_os = "windows")]
        {
            self.cpu_temperature.temperature_c()
        }
        #[cfg(not(any(target_os = "linux", target_os = "windows")))]
        {
            None
        }
    }

    pub fn cpu_temperature_setup_needed(&self) -> bool {
        #[cfg(target_os = "windows")]
        {
            self.cpu_temperature.setup_needed()
        }
        #[cfg(not(target_os = "windows"))]
        {
            false
        }
    }

    pub fn cpu_temperature_diagnostic(&self) -> &str {
        #[cfg(target_os = "windows")]
        {
            self.cpu_temperature.diagnostic()
        }
        #[cfg(not(target_os = "windows"))]
        {
            "No supported CPU temperature sensor reports a reading."
        }
    }

    pub fn cpu_temperature_status(&self) -> &str {
        #[cfg(target_os = "windows")]
        {
            self.cpu_temperature.status()
        }
        #[cfg(not(target_os = "windows"))]
        {
            "native"
        }
    }
}

#[cfg(target_os = "windows")]
/// Launch privileged sensor setup only after explicit user confirmation.
/// Routine telemetry collection never calls this entry point.
pub fn enable_cpu_sensors() -> crate::Result<()> {
    libre::enable_cpu_sensors().map_err(crate::Error::Other)
}

#[cfg(target_os = "windows")]
pub use libre::{SensorTask, sensor_task};

/// Turn on or off the task that starts the CPU sensor helper without a UAC prompt: one prompt now.
#[cfg(target_os = "windows")]
pub fn set_sensor_task(on: bool) -> crate::Result<()> {
    libre::set_sensor_task(on).map_err(crate::Error::Other)
}

/// What `opengg cpu-sensor-task` runs, elevated: `Err` holds the exit code.
#[cfg(target_os = "windows")]
pub fn cpu_sensor_task_command(install: bool, sid: &str) -> std::result::Result<(), u8> {
    libre::cpu_sensor_task_command(install, sid)
}

impl Default for StatsCollector {
    fn default() -> Self {
        Self::new()
    }
}
