//! [EXPERIMENTAL] Isolate threshold application from GG's unrelated deployment commands.
//! Uses the complete primary table from a caller-selected GG trace, changing only W.
//! Never uploads an onboard profile, macro table, lighting or secondary thresholds.

use anyhow::{Context, Result, ensure};
use clap::Parser;
use opengg::devices::hid_reports::{
    Apex2024Threshold, Apex2024ThresholdCommand, ApexVolatileProfileCommand, HidDeviceType, HidReportBuilder,
    KEYBOARD_REPORT_SIZE,
};

#[derive(Parser)]
struct Args {
    /// JSONL trace recorded from GG on this keyboard, with the current primary thresholds.
    trace: std::path::PathBuf,
    /// W's new distance, in tenths of a millimetre (1 or 40 only).
    #[arg(long, value_parser = clap::value_parser!(u16).range(1..=40))]
    tenths_mm: u16,
    /// Also send GG's volatile-profile selector after the primary table.
    #[arg(long)]
    volatile: bool,
    /// Without this flag, only validate the trace and print the planned change.
    #[arg(long)]
    send: bool,
}

fn main() -> Result<()> {
    let args = Args::parse();
    ensure!(matches!(args.tenths_mm, 1 | 40), "Use 1 (0.1 mm) or 40 (4.0 mm)");
    let text = std::fs::read_to_string(&args.trace).context("Read GG trace")?;
    let mut latest = None;
    for line in text.lines() {
        let record: serde_json::Value = serde_json::from_str(line).context("Invalid trace record")?;
        if record["api"] == "DeviceIoControl.in"
            && record["code"] == "0xb0191"
            && record["length"] == 643
            && let Some(hex) = record["bytes"].as_str().filter(|hex| hex.starts_with("003147"))
        {
            ensure!(hex.len() == 1286 && hex.is_ascii(), "Invalid threshold report length");
            let bytes = (0..hex.len())
                .step_by(2)
                .map(|index| u8::from_str_radix(&hex[index..index + 2], 16))
                .collect::<std::result::Result<Vec<_>, _>>()?;
            ensure!(
                bytes[207..].iter().all(|byte| *byte == 0),
                "Unexpected threshold report tail"
            );
            latest = Some(
                bytes[3..207]
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .map(|key| Apex2024Threshold {
                        hid: key[0],
                        trigger: key[1],
                        reset: key[2],
                    })
                    .collect::<Vec<_>>(),
            );
        }
    }
    let mut entries = latest.context("No complete primary threshold report in this trace")?;
    let w = entries
        .iter_mut()
        .find(|entry| entry.hid == 0x1a)
        .context("Missing W")?;
    let (trigger, reset) = if args.tenths_mm == 1 { (5, 5) } else { (215, 201) };
    println!(
        "[EXPERIMENTAL] Only W: raw ({}, {}) -> ({trigger}, {reset}); volatile selector: {}",
        w.trigger, w.reset, args.volatile
    );
    w.trigger = trigger;
    w.reset = reset;
    let builder = HidReportBuilder::new(HidDeviceType::Keyboard);
    let mut feature = vec![0; Apex2024ThresholdCommand::REPORT_SIZE];
    builder.build_report(Apex2024ThresholdCommand { entries: &entries }, &mut feature)?;
    let mut volatile = vec![0; KEYBOARD_REPORT_SIZE];
    builder.build_report(ApexVolatileProfileCommand, &mut volatile)?;
    if !args.send {
        println!("Validated only. No device opened and no HID report sent.");
        return Ok(());
    }
    // GG continuously redeploys settings; the comparison would otherwise be inconclusive.
    let processes = sysinfo::System::new_all().context("cannot list processes to check that GG is closed")?;
    ensure!(
        !processes.processes().values().any(|process| process
            .name()
            .to_string_lossy()
            .to_ascii_lowercase()
            .starts_with("steelseries")),
        "Close all SteelSeries GG processes before this test"
    );
    let api = hidapi::HidApi::new().context("Initialize HID")?;
    let devices: Vec<_> = api
        .device_list()
        .filter(|info| {
            info.vendor_id() == 0x1038
                && info.product_id() == 0x1640
                && info.interface_number() == 1
                && info.usage_page() == 0xffc0
                && info.usage() == 1
        })
        .collect();
    ensure!(
        devices.len() == 1,
        "Expected exactly one Apex Pro 2024 control endpoint"
    );
    let device = api
        .open_path(devices[0].path())
        .context("Open Apex Pro 2024 interface 1")?;
    device
        .send_feature_report(&feature)
        .context("Send primary threshold table; hardware state unknown on failure")?;
    if args.volatile {
        std::thread::sleep(std::time::Duration::from_millis(20));
        let written = device
            .write(&volatile)
            .context("Select volatile profile; thresholds may already have changed")?;
        ensure!(
            written == volatile.len(),
            "Short volatile selector write; hardware state unknown"
        );
    }
    println!("Reports sent. No read-back verification: physically test W before drawing conclusions.");
    Ok(())
}
