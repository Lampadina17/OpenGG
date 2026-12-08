//! Read-only GUI telemetry. This module neither accesses devices nor changes profiles.

use std::time::Instant;

use serde::Serialize;

use crate::screen::{SCREEN_HEIGHT, SCREEN_WIDTH};
use crate::stats::{StatsCollector, SystemStats, gamesense};

pub struct Monitor {
    collector: StatsCollector,
    started: Instant,
}

#[derive(Serialize)]
pub struct Snapshot {
    width: usize,
    height: usize,
    warming_up: bool,
    frames: Vec<Frame>,
    warnings: Vec<String>,
    gpu_adapters: Vec<crate::stats::gpu::GpuAdapter>,
    gpu_name: Option<String>,
    cpu_setup_needed: bool,
    cpu_sensor_state: String,
}

#[derive(Serialize)]
struct Frame {
    event: &'static str,
    title: String,
    bytes: Vec<u8>,
}

impl Monitor {
    pub fn new() -> Self {
        Self {
            collector: StatsCollector::new(),
            started: Instant::now(),
        }
    }

    pub fn snapshot(&mut self, gpu: Option<&str>) -> Snapshot {
        let stats = self.collector.snapshot_for_gpu(gpu);
        let mut snapshot = snapshot_from(&stats, self.started.elapsed() < sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
        snapshot.gpu_adapters = self.collector.gpu_adapters();
        snapshot.cpu_setup_needed = self.collector.cpu_temperature_setup_needed();
        snapshot.cpu_sensor_state = self.collector.cpu_temperature_status().to_string();
        if stats.cpu.temperature_c.is_none() {
            snapshot
                .warnings
                .retain(|warning| !warning.starts_with("CPU temperature"));
            snapshot.warnings.insert(
                0,
                format!(
                    "CPU temperature unavailable: {}",
                    self.collector.cpu_temperature_diagnostic()
                ),
            );
        }
        snapshot
    }
}

fn snapshot_from(stats: &SystemStats, warming_up: bool) -> Snapshot {
    let frames = stats
        .events()
        .iter()
        .filter_map(|event| {
            if warming_up && event.event == crate::stats::EVENT_CPU {
                return None;
            }
            let screen = gamesense::screen_event(event)?;
            let title = event
                .frame
                .iter()
                .find(|(name, _)| name == "title")
                .map(|(_, value)| value.clone())
                .unwrap_or_else(|| event.event.to_string());
            Some(Frame {
                event: event.event,
                title,
                bytes: screen.render().data().to_vec(),
            })
        })
        .collect();
    let mut warnings = Vec::new();
    if stats.cpu.temperature_c.is_none() {
        #[cfg(target_os = "windows")]
        warnings.push("CPU temperature unavailable: enable the bundled CPU sensors helper.".to_string());
        #[cfg(not(target_os = "windows"))]
        warnings.push("CPU temperature unavailable: no supported sensor reports a reading.".to_string());
    }
    if stats.gpu.is_none() {
        warnings.push("GPU telemetry is unavailable from the current collector.".to_string());
    } else if let Some(gpu) = &stats.gpu {
        if gpu.temperature_c.is_none() {
            warnings
                .push("No GPU temperature sensor answers for this adapter: the TEMP screen says GPU: N/A.".to_string());
        }
        if gpu.usage_percent.is_none() {
            warnings.push("GPU load is not available yet; the display shows N/A, not 0%.".to_string());
        }
        if gpu.clock_mhz.is_none() && gpu.memory_used_bytes.is_some() && gpu.memory_total_bytes.is_some() {
            warnings.push("GPU clock is unavailable; the second GPU line shows memory usage instead.".to_string());
        }
    }
    Snapshot {
        width: SCREEN_WIDTH,
        height: SCREEN_HEIGHT,
        warming_up,
        frames,
        warnings,
        gpu_adapters: Vec::new(),
        gpu_name: stats.gpu.as_ref().map(|gpu| gpu.name.clone()),
        cpu_setup_needed: false,
        cpu_sensor_state: "unavailable".to_string(),
    }
}
