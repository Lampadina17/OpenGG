//! CPU temperatures from the bundled LibreHardwareMonitor helper, over a local
//! per-user read-only pipe. No external application or HTTP server is required.

use serde_json::Value;

#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
pub use windows::{CpuProbe, SensorTask, cpu_sensor_task_command, enable_cpu_sensors, sensor_task, set_sensor_task};

struct Reading {
    value: Option<f32>,
    status: String,
    detail: String,
}

fn parse_frame(bytes: &[u8], now_ms: u64) -> Result<Reading, String> {
    let frame: Value = serde_json::from_slice(bytes).map_err(|error| error.to_string())?;
    let timestamp = frame["timestamp_ms"].as_u64().ok_or("Missing sensor timestamp")?;
    let mut status = frame["status"].as_str().ok_or("Missing sensor status")?.to_string();
    if frame["protocol"].as_u64() != Some(1)
        || (status == "ready" && now_ms.saturating_sub(timestamp) > 5000)
        || timestamp.saturating_sub(now_ms) > 1000
    {
        return Err("Stale or incompatible CPU sensor helper".to_string());
    }
    if !matches!(
        status.as_str(),
        "ready" | "starting" | "driver_unavailable" | "administrator_required" | "no_sensor" | "sensor_error"
    ) {
        return Err("Unknown CPU sensor helper status".to_string());
    }
    let mut detail: String = frame["detail"]
        .as_str()
        .unwrap_or_default()
        .chars()
        .take(1024)
        .collect();
    let value = if status == "ready" {
        temperature_from(&frame)
    } else {
        None
    };
    if status == "ready" && value.is_none() {
        status = "no_sensor".to_string();
        if detail.is_empty() {
            detail = "LibreHardwareMonitor found no usable CPU package or core temperature.".to_string();
        }
    }
    Ok(Reading { value, status, detail })
}

fn temperature_from(tree: &Value) -> Option<f32> {
    fn visit(node: &Value, best: &mut Option<(u8, f32)>) {
        if let Some((rank, value)) = reading(node)
            && best.is_none_or(|(previous_rank, previous_value)| {
                rank < previous_rank || (rank == previous_rank && value > previous_value)
            })
        {
            *best = Some((rank, value));
        }
        if let Some(children) = node.get("Children").and_then(Value::as_array) {
            for child in children {
                visit(child, best);
            }
        }
    }
    let mut best = None;
    visit(tree, &mut best);
    best.map(|(_, value)| value)
}

fn reading(node: &Value) -> Option<(u8, f32)> {
    let id = node.get("SensorId")?.as_str()?;
    let parts: Vec<&str> = id.split('/').collect();
    if parts.len() != 5
        || !parts[0].is_empty()
        || !matches!(parts[1], "intelcpu" | "amdcpu")
        || parts[2].parse::<usize>().is_err()
        || parts[3] != "temperature"
        || parts[4].parse::<usize>().is_err()
    {
        return None;
    }
    if let Some(kind) = node.get("Type").and_then(Value::as_str)
        && !kind.eq_ignore_ascii_case("Temperature")
    {
        return None;
    }
    let name = node
        .get("Text")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_ascii_lowercase();
    // Distance to TjMax is a delta, not the CPU's absolute temperature.
    if name.contains("distance") || name.contains("tjmax") || name.contains("tj max") {
        return None;
    }
    let celsius = if let Some(raw) = node.get("RawValue") {
        raw.as_f64()? as f32
    } else {
        formatted_temperature(node.get("Value")?.as_str()?)?
    };
    if !celsius.is_finite() || !(-20.0..=150.0).contains(&celsius) {
        return None;
    }
    let rank = if name.contains("package") || (name.contains("tdie") && !name.contains("ccd")) {
        0
    } else if name.contains("core max") {
        1
    } else if name.contains("tctl") {
        2
    } else if name.starts_with("cpu core") || name.starts_with("core #") || name.contains("core average") {
        3
    } else {
        4
    };
    Some((rank, celsius))
}

fn formatted_temperature(text: &str) -> Option<f32> {
    let text = text.trim();
    let (number, fahrenheit) = if let Some(number) = text.strip_suffix("°C") {
        (number, false)
    } else {
        (text.strip_suffix("°F")?, true)
    };
    let value: f32 = number.trim().replace(',', ".").parse().ok()?;
    Some(if fahrenheit { (value - 32.0) * 5.0 / 9.0 } else { value })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sensor(id: &str, name: &str, value: Value) -> Value {
        json!({"SensorId": id, "Text": name, "Value": value})
    }

    #[test]
    fn prefers_package_or_tdie_over_core_chiplet_and_control_temperatures() {
        let intel = json!({"Children": [
            sensor("/intelcpu/0/temperature/0", "CPU Core #1", json!("70.0 °C")),
            sensor("/intelcpu/0/temperature/1", "CPU Package", json!("62.5 °C")),
            sensor("/intelcpu/0/temperature/2", "CPU Core #1 Distance to TjMax", json!("90.0 °C")),
            sensor("/gpu-amd/0/temperature/0", "CPU Package", json!("95.0 °C"))
        ]});
        assert_eq!(temperature_from(&intel), Some(62.5));
        let amd = json!({"Children": [
            sensor("/amdcpu/0/temperature/0", "Core (Tctl)", json!("75.0 °C")),
            sensor("/amdcpu/0/temperature/1", "Core (Tdie)", json!("55.0 °C")),
            sensor("/amdcpu/0/temperature/2", "CCD1 (Tdie)", json!("82.0 °C"))
        ]});
        assert_eq!(temperature_from(&amd), Some(55.0));
    }

    #[test]
    fn reads_new_raw_values_and_old_localised_or_fahrenheit_values() {
        let mut node = sensor("/amdcpu/0/temperature/0", "Core (Tctl/Tdie)", json!("140.0 °F"));
        assert_eq!(temperature_from(&node), Some(60.0));
        node["RawValue"] = json!(61.25);
        assert_eq!(temperature_from(&node), Some(61.25));
        assert_eq!(formatted_temperature(" 48,5\u{a0}°C "), Some(48.5));
        assert_eq!(formatted_temperature("40.0 %"), None);
    }

    #[test]
    fn refuses_missing_invalid_and_non_cpu_sensors_instead_of_fabricating_a_reading() {
        for id in [
            "/lpc/nct/temperature/0",
            "/gpu-nvidia/0/temperature/0",
            "/amdcpu/0/load/0",
        ] {
            assert_eq!(temperature_from(&sensor(id, "CPU", json!("60.0 °C"))), None);
        }
        for value in ["NaN °C", "inf °C", "999.0 °C", "-99.0 °C", "-"] {
            assert_eq!(
                temperature_from(&sensor("/intelcpu/0/temperature/0", "CPU Package", json!(value))),
                None
            );
        }
        let mut node = sensor("/intelcpu/0/temperature/0", "CPU Package", json!("60.0 °C"));
        node["RawValue"] = Value::Null;
        assert_eq!(temperature_from(&node), None);
        assert_eq!(temperature_from(&json!({"Children": []})), None);
    }

    #[test]
    fn uses_the_hottest_equivalent_cpu_sensor_when_no_package_is_exposed() {
        let tree = json!({"Children": [{"Children": [
            sensor("/intelcpu/0/temperature/0", "CPU Core #1", json!("42.0 °C")),
            sensor("/intelcpu/0/temperature/1", "CPU Core #2", json!("51.0 °C"))
        ]}]});
        assert_eq!(temperature_from(&tree), Some(51.0));
    }

    #[test]
    fn helper_frames_require_current_timestamps_and_a_compatible_protocol() {
        let mut frame = json!({"protocol": 1, "timestamp_ms": 10000, "status": "ready",
            "detail": "", "Children": [sensor("/intelcpu/0/temperature/0", "CPU Package", json!("48.0 °C"))]});
        assert_eq!(
            parse_frame(frame.to_string().as_bytes(), 10000).unwrap().value,
            Some(48.0)
        );
        assert!(parse_frame(frame.to_string().as_bytes(), 16000).is_err());
        frame["protocol"] = json!(2);
        assert!(parse_frame(frame.to_string().as_bytes(), 10000).is_err());
        frame["protocol"] = json!(1);
        frame["status"] = json!("driver_unavailable");
        let reading = parse_frame(frame.to_string().as_bytes(), 10000).unwrap();
        assert_eq!(reading.status, "driver_unavailable");
        assert_eq!(reading.value, None);
        assert!(reading.detail.is_empty());
    }
}
