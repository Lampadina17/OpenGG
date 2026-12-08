use std::sync::Arc;
use std::time::Duration;

use parking_lot::Mutex;
use sysinfo::MINIMUM_CPU_UPDATE_INTERVAL;

use opengg::stats::{StatsCollector, SystemStats};
use opengg::{Error, Result};

/// Show the system statistics of the machine.
pub(crate) async fn cmd_stats(json: bool, watch: bool, interval: u64) -> Result<()> {
    let collector = Arc::new(Mutex::new(StatsCollector::new()));

    // The CPU load is a delta between two samples: give sysinfo its window
    // before the first one, otherwise the value is meaningless.
    tokio::time::sleep(MINIMUM_CPU_UPDATE_INTERVAL + Duration::from_millis(50)).await;

    loop {
        let worker = collector.clone();
        let stats = tokio::task::spawn_blocking(move || worker.lock().snapshot())
            .await
            .map_err(|e| Error::Other(format!("System stats collection failed: {e}")))?;

        if json {
            println!("{}", serde_json::to_string_pretty(&stats)?);
        } else {
            print_stats(&stats);
        }

        if !watch {
            break;
        }

        tokio::time::sleep(Duration::from_secs(interval.max(1))).await;
    }

    Ok(())
}

/// Print a sample as a short table.
fn print_stats(stats: &SystemStats) {
    let cpu = &stats.cpu;
    let memory = &stats.memory;

    println!("🖥️  System stats — {}", stats.timestamp.format("%Y-%m-%d %H:%M:%S UTC"));
    println!("   CPU  {}", if cpu.brand.is_empty() { "unknown" } else { &cpu.brand });
    println!("        load {:.1}% over {} cores", cpu.usage_percent, cpu.core_count);
    if let Some(mhz) = cpu.frequency_mhz {
        println!("        clock {:.2} GHz", mhz as f64 / 1000.0);
    }
    if let Some(celsius) = cpu.temperature_c {
        println!("        package {celsius:.0} °C");
    }

    match &stats.gpu {
        Some(gpu) => {
            println!("   GPU  {} ({})", gpu.name, gpu.vendor.as_str());
            if let Some(usage) = gpu.usage_percent {
                println!("        load {usage:.1}%");
            }
            if let Some(celsius) = gpu.temperature_c {
                println!("        core {celsius:.0} °C");
            }
            if let (Some(used), Some(total)) = (gpu.memory_used_bytes, gpu.memory_total_bytes)
                && total > 0
            {
                println!(
                    "        vram {:.1} / {:.1} GB",
                    used as f64 / 1024.0 / 1024.0 / 1024.0,
                    total as f64 / 1024.0 / 1024.0 / 1024.0
                );
            }
        }
        None => println!("   GPU  no source available"),
    }

    println!(
        "   RAM  {:.1} / {:.1} GB ({:.1}%)",
        memory.used_bytes as f64 / 1024.0 / 1024.0 / 1024.0,
        memory.total_bytes as f64 / 1024.0 / 1024.0 / 1024.0,
        memory.usage_percent
    );
}
