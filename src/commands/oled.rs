//! `opengg oled`: the Apex Pro TKL 2023 (`0x1628`) OLED commands, from upstream. [EXPERIMENTAL]

use opengg::devices::hid_reports::{Apex2022DisplayCommand, HidReportBuilder, PROFILE_CHUNK_REPORT_SIZE};
use opengg::devices::keyboards::apex_pro::tkl_2023::caps::{OledImage, model_caps};
use opengg::devices::keyboards::oled;
use opengg::devices::{DeviceManager, DeviceType, HidDeviceType};
use opengg::{Error, Result};

use crate::cli::OledAction;

pub(crate) async fn cmd_oled(manager: &DeviceManager, action: OledAction) -> Result<()> {
    let bitmap: Option<[u8; oled::OLED_FRAME_LEN]> = match &action {
        OledAction::Show { file, .. } => {
            let bytes = tokio::fs::read(file)
                .await
                .map_err(|e| Error::Other(format!("read {}: {e}", file.display())))?;
            Some(oled::frame_from_file(&bytes)?)
        }
        OledAction::TestPattern { .. } => {
            println!("Test pattern: a one-pixel line across the top of the OLED");
            Some(oled::test_pattern())
        }
        OledAction::Reset { .. } => None,
    };
    let command = match (&bitmap, &action) {
        (Some(frame), OledAction::Show { onboard: true, .. }) => Apex2022DisplayCommand::OnboardImage(frame),
        (Some(frame), _) => Apex2022DisplayCommand::Oled(frame),
        (None, _) => Apex2022DisplayCommand::OledReset,
    };
    let (dry_run, yes) = match action {
        OledAction::Show { dry_run, yes, .. } => (dry_run, yes),
        OledAction::TestPattern { dry_run } | OledAction::Reset { dry_run } => (dry_run, false),
    };

    if dry_run {
        let mut buf = vec![0u8; PROFILE_CHUNK_REPORT_SIZE];
        let size = HidReportBuilder::new(HidDeviceType::Keyboard).build_report(command, &mut buf)?;
        println!("dry run, nothing sent: Apex Pro TKL 2023 (0x1628) report [EXPERIMENTAL]");
        super::actuation::print_report(&buf[..size]);
        return Ok(());
    }
    if command.is_persistent() && !yes {
        return Err(Error::InvalidConfig(
            "--onboard writes an image the keyboard keeps, and was never sent from OpenGG: add --yes (unsafe mode \
             must also be on), or --dry-run to see the report"
                .to_string(),
        ));
    }

    let keyboard_info = manager
        .devices_by_type(DeviceType::Keyboard)
        .into_iter()
        .find(|info| model_caps(info.product_id).is_some_and(|caps| caps.oled == OledImage::RowMajor))
        .ok_or_else(|| {
            Error::DeviceNotFound("no keyboard with this OLED is connected (built for 0x1628)".to_string())
        })?;
    println!("Using keyboard: {}", keyboard_info.name);
    let mut keyboard = manager.open_keyboard(keyboard_info)?;
    crate::warn_if_gg_engine_running();
    keyboard.send_display_command(command)?;
    println!("Sent [EXPERIMENTAL: tested upstream on the 0x1628, not here]");
    Ok(())
}
