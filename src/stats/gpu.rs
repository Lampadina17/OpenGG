//! Best-effort GPU telemetry.
//!
//! GG reads the GPU through LibreHardwareMonitor. `sysinfo` has no portable GPU
//! support, so this probe uses DXGI/PDH on Windows, vendor tools or DRM sysfs on
//! other paths, and reports missing readings instead of inventing sensor data.

use serde::Serialize;
use std::path::{Path, PathBuf};

#[cfg(target_os = "windows")]
mod adl;
#[cfg(target_os = "windows")]
mod windows;

/// An adapter identity, separate from its current sensor readings.
#[derive(Clone, Debug, Serialize)]
pub struct GpuAdapter {
    pub id: String,
    pub name: String,
    pub vendor: GpuVendor,
}

/// Vendor a sample came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum GpuVendor {
    Nvidia,
    Amd,
    Intel,
    Unknown,
}

impl GpuVendor {
    /// Lowercase vendor name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Nvidia => "nvidia",
            Self::Amd => "amd",
            Self::Intel => "intel",
            Self::Unknown => "unknown",
        }
    }
}

/// A single GPU sample. Every field is optional: a source usually reports only
/// part of them.
#[derive(Clone, Debug, Serialize)]
pub struct GpuStats {
    /// Vendor that produced the sample.
    pub vendor: GpuVendor,
    /// Device name, as reported by the source.
    pub name: String,
    /// Load in percent.
    pub usage_percent: Option<f32>,
    /// Core temperature in degrees Celsius.
    pub temperature_c: Option<f32>,
    /// Core clock in MHz.
    pub clock_mhz: Option<u64>,
    /// Used video memory in bytes.
    pub memory_used_bytes: Option<u64>,
    /// Total video memory in bytes.
    pub memory_total_bytes: Option<u64>,
}

/// Where GPU samples come from.
#[derive(Clone, Debug)]
enum Backend {
    #[cfg(target_os = "windows")]
    Windows(std::sync::Arc<parking_lot::Mutex<windows::WindowsProbe>>),
    /// `nvidia-smi` query.
    Nvidia(PathBuf),
    /// A DRM card exposing the sysfs nodes the amdgpu and xe drivers provide.
    #[cfg(target_os = "linux")]
    Drm(PathBuf),
    /// No source available.
    None,
}

/// Probes the local GPU. Cheap to build, samples on demand.
#[derive(Clone, Debug)]
pub struct GpuProbe {
    backend: Backend,
}

impl GpuProbe {
    /// Detect the available source without launching external programs.
    pub fn detect() -> Self {
        #[cfg(target_os = "windows")]
        if let Some(probe) = windows::WindowsProbe::new() {
            return Self {
                backend: Backend::Windows(std::sync::Arc::new(parking_lot::Mutex::new(probe))),
            };
        }
        if let Some(path) = find_nvidia_smi() {
            return Self {
                backend: Backend::Nvidia(path),
            };
        }

        #[cfg(target_os = "linux")]
        if let Some(card) = find_drm_card() {
            return Self {
                backend: Backend::Drm(card),
            };
        }

        Self { backend: Backend::None }
    }

    /// Whether a source is available at all.
    pub fn is_available(&self) -> bool {
        !matches!(self.backend, Backend::None)
    }

    /// Take a sample, or `None` when no source answers.
    pub fn sample(&self) -> Option<GpuStats> {
        self.sample_selected(None)
    }

    /// Select a stable adapter identity, or automatically use the busiest adapter.
    pub fn sample_selected(&self, adapter: Option<&str>) -> Option<GpuStats> {
        #[cfg(not(target_os = "windows"))]
        if adapter.is_some() {
            return None;
        }
        match &self.backend {
            #[cfg(target_os = "windows")]
            Backend::Windows(probe) => probe.lock().sample(adapter),
            Backend::Nvidia(path) => {
                if adapter.is_some() {
                    None
                } else {
                    sample_nvidia(path)
                }
            }
            #[cfg(target_os = "linux")]
            Backend::Drm(card) => sample_drm(card),
            Backend::None => None,
        }
    }

    pub fn adapters(&self) -> Vec<GpuAdapter> {
        #[cfg(target_os = "windows")]
        if let Backend::Windows(probe) = &self.backend {
            return probe.lock().adapters();
        }
        Vec::new()
    }
}

impl Default for GpuProbe {
    fn default() -> Self {
        Self::detect()
    }
}

/// Look for `nvidia-smi` in `PATH`.
fn find_nvidia_smi() -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        for name in ["nvidia-smi", "nvidia-smi.exe"] {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

/// Query the first GPU through `nvidia-smi`.
fn sample_nvidia(path: &Path) -> Option<GpuStats> {
    let mut command = std::process::Command::new(path);
    command.args([
        "--query-gpu=utilization.gpu,temperature.gpu,clocks.current.graphics,memory.used,memory.total,name",
        "--format=csv,noheader,nounits",
    ]);

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: the probe must not flash a console on Windows.
        command.creation_flags(0x0800_0000);
    }

    let output = command.output().ok()?;
    if !output.status.success() {
        return None;
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let line = stdout.lines().next()?.trim();
    if line.is_empty() {
        return None;
    }

    // "23, 45, 1200, 1024, 8192, NVIDIA GeForce RTX 3070"
    let fields: Vec<&str> = line.split(',').map(str::trim).collect();
    if fields.len() < 6 {
        return None;
    }

    Some(GpuStats {
        vendor: GpuVendor::Nvidia,
        name: fields[5].to_string(),
        usage_percent: fields[0].parse::<f32>().ok(),
        temperature_c: fields[1].parse::<f32>().ok(),
        clock_mhz: fields[2].parse::<u64>().ok(),
        // nvidia-smi reports MiB.
        memory_used_bytes: fields[3].parse::<f64>().ok().map(|mib| (mib * 1024.0 * 1024.0) as u64),
        memory_total_bytes: fields[4].parse::<f64>().ok().map(|mib| (mib * 1024.0 * 1024.0) as u64),
    })
}

/// Find a DRM card whose driver exposes the load and memory nodes.
#[cfg(target_os = "linux")]
fn find_drm_card() -> Option<PathBuf> {
    let entries = std::fs::read_dir("/sys/class/drm").ok()?;
    let mut cards: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default();
            name.starts_with("card") && !name.contains('-')
        })
        .collect();
    cards.sort();

    cards.into_iter().find(|card| {
        let device = card.join("device");
        device.join("gpu_busy_percent").is_file() || device.join("mem_info_vram_total").is_file()
    })
}

/// Read a GPU sample from the DRM sysfs nodes.
#[cfg(target_os = "linux")]
fn sample_drm(card: &Path) -> Option<GpuStats> {
    let device = card.join("device");

    let driver = read_uevent_value(&device.join("uevent"), "DRIVER").unwrap_or_default();
    let slot = read_uevent_value(&device.join("uevent"), "PCI_SLOT_NAME").unwrap_or_default();

    let vendor = match driver.as_str() {
        "amdgpu" => GpuVendor::Amd,
        "i915" | "xe" => GpuVendor::Intel,
        _ => GpuVendor::Unknown,
    };

    let name = if slot.is_empty() {
        format!("{driver} GPU")
    } else {
        format!("{driver} GPU ({slot})")
    };

    let usage_percent = read_number::<u64>(&device.join("gpu_busy_percent"))
        .map(|value| value as f32)
        .filter(|value| (0.0..=100.0).contains(value));

    let temperature_c = crate::stats::hwmon::temperature_in(&device.join("hwmon"));

    let memory_used_bytes = read_number::<u64>(&device.join("mem_info_vram_used"));
    let memory_total_bytes = read_number::<u64>(&device.join("mem_info_vram_total"));

    if usage_percent.is_none() && temperature_c.is_none() && memory_used_bytes.is_none() && memory_total_bytes.is_none()
    {
        return None;
    }

    Some(GpuStats {
        vendor,
        name,
        usage_percent,
        temperature_c,
        clock_mhz: None,
        memory_used_bytes,
        memory_total_bytes,
    })
}

/// Read a `KEY=value` line out of a sysfs `uevent` file.
#[cfg(target_os = "linux")]
fn read_uevent_value(path: &Path, key: &str) -> Option<String> {
    let content = std::fs::read_to_string(path).ok()?;
    content.lines().find_map(|line| {
        let (name, value) = line.split_once('=')?;
        if name == key { Some(value.to_string()) } else { None }
    })
}

/// Read a whole number out of a sysfs file.
#[cfg(target_os = "linux")]
fn read_number<T: std::str::FromStr>(path: &Path) -> Option<T> {
    std::fs::read_to_string(path).ok()?.trim().parse().ok()
}
