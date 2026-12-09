//! `opengg actuation`: the live analog-key settings of the wired Apex Pro TKL 2023 (`0x1628`), from upstream; the
//! unverified `0x2D` guess elsewhere.

use opengg::devices::hid_reports::HallLayer;
use opengg::devices::keyboards::apex_pro::tkl_2023::caps::model_caps;
use opengg::devices::keyboards::apex_pro::tkl_2023::{AnalogSetting, analog_report, key_actuation_setting};
use opengg::devices::{DeviceManager, DeviceType, KeyMappingDatabase, product_ids};
use opengg::{Error, Result};

use crate::cli::{ActuationAction, parse_key_name};

/// Print a report as hex, report-ID byte first, with its zero tail summarised.
pub(crate) fn print_report(report: &[u8]) {
    let used = report.iter().rposition(|&b| b != 0).map_or(1, |i| i + 1);
    for line in report[..used].chunks(16) {
        println!(
            "  {}",
            line.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ")
        );
    }
    if used < report.len() {
        println!(
            "  ... then {} zero bytes ({} in all)",
            report.len() - used,
            report.len()
        );
    }
}

/// `KEY=MM` -> (HID usage on the Apex Pro TKL 2023, tenths of a mm).
fn key_change(pair: &str) -> Result<(u8, u8)> {
    let (name, mm) = pair
        .split_once('=')
        .ok_or_else(|| Error::InvalidConfig(format!("{pair}: expected KEY=MM, e.g. W=1.0")))?;
    let key = parse_key_name(name).ok_or_else(|| Error::InvalidConfig(format!("unknown key name {name}")))?;
    let hid = KeyMappingDatabase::new()
        .get_mapping(product_ids::APEX_PRO_TKL_2023)
        .and_then(|mapping| mapping.get_key_address(key))
        .map(|address| address.hid_code)
        .ok_or_else(|| Error::InvalidConfig(format!("{name} is not a key of the Apex Pro TKL 2023")))?;
    let mm: f32 = mm.parse().map_err(|e| Error::InvalidConfig(format!("{pair}: {e}")))?;
    if !(0.1..=4.0).contains(&mm) {
        return Err(Error::InvalidConfig(format!("{pair}: actuation must be 0.1-4.0 mm")));
    }
    Ok((hid, (mm * 10.0).round() as u8))
}

fn setting_for(action: &ActuationAction) -> Result<(AnalogSetting, bool)> {
    let layer = |second: bool| if second { HallLayer::Second } else { HallLayer::Primary };
    let actuation = |tenths: u8, second: bool| AnalogSetting::Actuation {
        layer: layer(second),
        tenths_mm: Some(tenths),
    };
    Ok(match action {
        ActuationAction::Set { mm, second, dry_run } => {
            if !(0.1..=4.0).contains(mm) {
                return Err(Error::InvalidConfig(
                    "Actuation point must be between 0.1mm and 4.0mm".to_string(),
                ));
            }
            (actuation((mm * 10.0).round() as u8, *second), *dry_run)
        }
        ActuationAction::SetValue { value, second, dry_run } => {
            if !(1..=40).contains(value) {
                return Err(Error::InvalidConfig(
                    "Actuation point value must be between 1 and 40".to_string(),
                ));
            }
            (actuation(*value, *second), *dry_run)
        }
        ActuationAction::SetKey { keys, second, dry_run } => {
            let changes = keys.iter().map(|pair| key_change(pair)).collect::<Result<Vec<_>>>()?;
            (key_actuation_setting(layer(*second), &changes)?, *dry_run)
        }
        ActuationAction::ClearSecond { dry_run } => (
            AnalogSetting::Actuation {
                layer: HallLayer::Second,
                tenths_mm: None,
            },
            *dry_run,
        ),
        ActuationAction::ReleaseMode { mode, dry_run } => {
            let mode = mode
                .parse()
                .map_err(|e| Error::InvalidConfig(format!("release mode: {e}")))?;
            (AnalogSetting::ReleaseMode(mode), *dry_run)
        }
        ActuationAction::RapidTrigger { sensitivity, dry_run } => {
            (AnalogSetting::RapidTriggerSensitivity(*sensitivity), *dry_run)
        }
        ActuationAction::RapidTap { state, dry_run } => (AnalogSetting::RapidTap(state == "on"), *dry_run),
        ActuationAction::RapidTapPairs { pairs, dry_run } => (AnalogSetting::RapidTapPairs(pairs.clone()), *dry_run),
    })
}

pub(crate) async fn cmd_actuation(manager: &DeviceManager, action: ActuationAction, yes: bool) -> Result<()> {
    let (setting, dry_run) = setting_for(&action)?;
    if dry_run {
        let (report, feature) = analog_report(&setting)?;
        let kind = if feature { "feature" } else { "output" };
        println!("dry run, nothing sent: Apex Pro TKL 2023 (0x1628) {kind} report [EXPERIMENTAL]");
        print_report(&report);
        return Ok(());
    }

    let keyboard_info = manager
        .first_device_of_type(DeviceType::Keyboard)
        .ok_or_else(|| Error::Other("No keyboard found".to_string()))?;
    println!("Using keyboard: {}", keyboard_info.name);
    let mut keyboard = manager.open_keyboard(keyboard_info)?;

    if model_caps(keyboard_info.product_id).is_some_and(|caps| caps.can_set_actuation_live) {
        if !setting.is_confirmed() && !yes {
            return Err(Error::InvalidConfig(
                "this setting is [EXPERIMENTAL] (never sent on hardware) and whether it survives unplugging is \
                 unknown: add --yes (unsafe mode must also be on), or --dry-run to see the report"
                    .to_string(),
            ));
        }
        crate::warn_if_gg_engine_running();
        // No APPLY/initialize: GG sends neither around these frames.
        let reply = keyboard.send_analog_setting(&setting)?;
        println!(
            "Sent (from GG's device spec; only `38 61` layer 0 was tested, upstream and not here; anything else is \
             [EXPERIMENTAL]); whether it survives unplugging is unknown"
        );
        match reply {
            Some(reply) => {
                println!("Board answered:");
                print_report(&reply);
            }
            None => println!("No 0x38 answer from the board"),
        }
        return Ok(());
    }

    let AnalogSetting::Actuation {
        layer: HallLayer::Primary,
        tenths_mm: Some(value),
    } = setting
    else {
        return Err(Error::InvalidConfig(
            "this setting is only defined for the wired Apex Pro TKL 2023 (0x1628)".to_string(),
        ));
    };
    if !yes {
        return Err(Error::InvalidConfig(
            "on this keyboard actuation goes out as the unverified 0x2D command [EXPERIMENTAL]: nothing is known about \
             what the board does with it; add --yes to send it"
                .to_string(),
        ));
    }
    keyboard.initialize()?;
    keyboard.set_actuation_point(value)?;
    keyboard.apply().await?;
    println!("Sent the unverified 0x2D actuation command [EXPERIMENTAL]");
    Ok(())
}
