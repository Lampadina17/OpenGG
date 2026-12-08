//! `opengg device`: device queries and settings of the wired Apex Pro TKL 2023 (`0x1628`), from upstream.
//! [EXPERIMENTAL]

use opengg::devices::hid_reports::{
    DeviceQueryCommand, HidCommand, HidReportBuilder, KEYBOARD_REPORT_SIZE, MetaToggleCommand, RegionWriteCommand,
};
use opengg::devices::keyboards::Keyboard;
use opengg::devices::keyboards::apex_pro::tkl_2023::ApexProTkl2023;
use opengg::devices::keyboards::apex_pro::tkl_2023::caps::model_caps;
use opengg::devices::{DeviceManager, DeviceType, HidDeviceType, KeyMappingDatabase, product_ids};
use opengg::fs_utils::secure_write_async;
use opengg::{Error, Result};

use super::actuation::print_report;
use crate::cli::{DeviceAction, parse_key_name};

/// The 0x1628, opened through the whitelist: off it, outside unsafe mode, the driver is not handed out.
fn open(manager: &DeviceManager) -> Result<Box<dyn Keyboard>> {
    let info = manager
        .devices_by_type(DeviceType::Keyboard)
        .into_iter()
        .find(|info| model_caps(info.product_id).is_some_and(|caps| caps.can_run_gen3_commands))
        .ok_or_else(|| {
            Error::DeviceNotFound("no keyboard that this command supports is connected (built for 0x1628)".to_string())
        })?;
    println!("Using keyboard: {}", info.name);
    let keyboard = manager.open_keyboard(info)?;
    crate::warn_if_gg_engine_running();
    Ok(keyboard)
}

fn driver(keyboard: &mut dyn Keyboard) -> Result<&mut ApexProTkl2023> {
    keyboard
        .gen3_device()
        .ok_or_else(|| opengg::devices::whitelist::not_tested("The Apex Pro TKL 2023 device commands"))
}

/// A key name of the 0x1628 or `0x<hid usage>`.
fn parse_hid(text: &str) -> Result<u8> {
    if let Some(hex) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        return u8::from_str_radix(hex, 16).map_err(|e| Error::InvalidConfig(format!("{text}: {e}")));
    }
    let key = parse_key_name(text).ok_or_else(|| Error::InvalidConfig(format!("unknown key name {text}")))?;
    KeyMappingDatabase::new()
        .get_mapping(product_ids::APEX_PRO_TKL_2023)
        .and_then(|mapping| mapping.get_key_address(key))
        .map(|address| address.hid_code)
        .ok_or_else(|| Error::InvalidConfig(format!("{text} is not a key of the Apex Pro TKL 2023")))
}

fn dry_run(command: impl HidCommand, what: &str) -> Result<()> {
    let mut buf = vec![0u8; KEYBOARD_REPORT_SIZE];
    let size = HidReportBuilder::new(HidDeviceType::Keyboard).build_report(command, &mut buf)?;
    println!("dry run, nothing sent [EXPERIMENTAL]: {what}");
    print_report(&buf[..size]);
    Ok(())
}

fn layout_name(id: u8) -> &'static str {
    DeviceQueryCommand::LAYOUTS
        .iter()
        .find(|&&(known, _)| known == id)
        .map_or("not named in GG's spec", |&(_, name)| name)
}

fn region_name(id: u8) -> &'static str {
    match id {
        // The spec's init derives a region from the layout when the board reports 0 or 255.
        0 | 255 => "unset",
        _ => RegionWriteCommand::REGIONS
            .iter()
            .find(|&&(known, _)| known == id)
            .map_or("not named in GG's spec", |&(_, name)| name),
    }
}

pub(crate) async fn cmd_device(manager: &DeviceManager, action: DeviceAction) -> Result<()> {
    match action {
        DeviceAction::Info => {
            let mut keyboard = open(manager)?;
            let board = driver(keyboard.as_mut())?;
            println!(
                "firmware: {}",
                board.poll_firmware_version()?.as_deref().unwrap_or("no answer")
            );
            match board.device_layout() {
                Ok(id) => println!("layout: {id} ({})", layout_name(id)),
                Err(e) => println!("layout: {e}"),
            }
            match board.device_region() {
                Ok(id) => println!("region: {id} ({})", region_name(id)),
                Err(e) => println!("region: {e}"),
            }
        }
        DeviceAction::MetaKey { key, yes, dry_run: dry } => {
            let hid = parse_hid(&key)?;
            if dry {
                return dry_run(MetaToggleCommand { hid }, "output report");
            }
            if !yes {
                return Err(Error::InvalidConfig(
                    "the meta-key assignment was never sent on hardware and whether it survives a power cycle is \
                     unknown: pass --yes (unsafe mode must also be on), or --dry-run"
                        .to_string(),
                ));
            }
            let mut keyboard = open(manager)?;
            driver(keyboard.as_mut())?.meta_key(hid)?;
            println!("Sent [EXPERIMENTAL]: SteelSeries key assigned to usage {hid:#04x}");
        }
        DeviceAction::Region { id, yes, dry_run: dry } => {
            if dry {
                return dry_run(RegionWriteCommand { region: id }, "output report (writes flash)");
            }
            if !yes {
                return Err(Error::InvalidConfig(
                    "the region write is persistent (it writes flash) and was never sent on hardware: pass --yes \
                     (unsafe mode must also be on), or --dry-run"
                        .to_string(),
                ));
            }
            let mut keyboard = open(manager)?;
            let board = driver(keyboard.as_mut())?;
            if board.device_region()? == id {
                println!("region already {id} ({}), nothing written", region_name(id));
                return Ok(());
            }
            board.write_region(id)?;
            println!("Sent [EXPERIMENTAL]: region {id} ({})", region_name(id));
        }
        DeviceAction::Macros { out } => {
            let mut keyboard = open(manager)?;
            let data = driver(keyboard.as_mut())?.read_macro_data()?;
            println!("{} bytes of macro data read [read-only, EXPERIMENTAL]", data.len());
            secure_write_async(out.clone(), data).await?;
            println!("written to {}", out.display());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_parse_by_name_or_hex_and_ids_are_named() {
        assert_eq!(parse_hid("0xF0").unwrap(), 0xF0);
        assert_eq!(parse_hid("A").unwrap(), 0x04);
        assert!(parse_hid("0xZZ").is_err());
        assert!(parse_hid("nokey").is_err());
        assert_eq!(layout_name(0), "US");
        assert_eq!(layout_name(2), "not named in GG's spec");
        assert_eq!(region_name(13), "japan");
        assert_eq!(region_name(255), "unset");
    }
}
