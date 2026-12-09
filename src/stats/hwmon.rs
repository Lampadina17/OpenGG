//! Linux hwmon helpers.
//!
//! `sysinfo` exposes the sensors it finds, but on Linux the CPU package
//! temperature is only reachable through the hwmon nodes the coretemp, k10temp
//! and zenpower drivers publish.

use std::path::{Path, PathBuf};

/// hwmon drivers that carry the CPU package temperature.
const CPU_HWMON_NAMES: &[&str] = &["coretemp", "k10temp", "zenpower", "cpu_thermal", "soc_thermal", "cpuss"];

/// CPU package temperature in degrees Celsius, when a driver exposes it.
pub fn cpu_temperature_c() -> Option<f32> {
    for hwmon in hwmon_dirs() {
        let Some(name) = read_trimmed(&hwmon.join("name")) else {
            continue;
        };
        if !CPU_HWMON_NAMES.contains(&name.as_str()) {
            continue;
        }
        if let Some(temperature) = sensor_temperature(&hwmon) {
            return Some(temperature);
        }
    }
    None
}

/// First temperature of a hwmon directory, in degrees Celsius.
pub fn temperature_in(hwmon_root: &Path) -> Option<f32> {
    hwmon_dirs_under(hwmon_root)
        .iter()
        .find_map(|hwmon| sensor_temperature(hwmon))
}

/// First temperature of one hwmon node (`/sys/class/hwmon/hwmonN`), in degrees Celsius.
///
/// `temp1` is the package sensor on coretemp (`Package id 0`) and k10temp (`Tctl`); the edge and junction sensors
/// of the amdgpu driver are `temp1` and `temp2`.
fn sensor_temperature(hwmon: &Path) -> Option<f32> {
    ["temp1_input", "temp2_input"]
        .iter()
        .find_map(|candidate| read_number::<u64>(&hwmon.join(candidate)))
        .map(|millidegrees| millidegrees as f32 / 1000.0)
}

/// Every hwmon directory exposed by the kernel.
fn hwmon_dirs() -> Vec<PathBuf> {
    hwmon_dirs_under(Path::new("/sys/class/hwmon"))
}

/// The hwmon directories below a root directory.
fn hwmon_dirs_under(root: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut dirs: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|name| name.starts_with("hwmon"))
        })
        .collect();
    dirs.sort();
    dirs
}

/// Read a trimmed string out of a sysfs file.
fn read_trimmed(path: &Path) -> Option<String> {
    Some(std::fs::read_to_string(path).ok()?.trim().to_string())
}

/// Read a whole number out of a sysfs file.
fn read_number<T: std::str::FromStr>(path: &Path) -> Option<T> {
    std::fs::read_to_string(path).ok()?.trim().parse().ok()
}
