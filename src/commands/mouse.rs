//! `opengg mouse`: the Modern family and the Rival 600, from upstream. [EXPERIMENTAL]

use colored::Colorize;
use opengg::devices::mice::{MouseProtocol, PollRateReadback, SettingAck, protocol_for as mouse_protocol_for};
use opengg::devices::{DeviceManager, DeviceType};
use opengg::{Error, Result};

use super::actuation::print_report;
use crate::cli::{MouseAction, active_stage_index, zone_index};
use crate::{require_color, warn_if_gg_engine_running};

/// A save to on-board memory is sent only with `--yes`. Checked before any mouse is looked up.
fn require_save_yes(action: &MouseAction) -> Result<()> {
    match action {
        MouseAction::Save { yes: false } => Err(Error::InvalidConfig(
            "saving writes the mouse's running settings to its on-board memory, including the DPI and polling rate \
             sent since it was plugged in; if opengg sent a colour, the save replaces the lighting effect stored by GG, \
             which opengg cannot write back. Nothing was sent; pass --yes to save"
                .to_string(),
        )),
        _ => Ok(()),
    }
}

/// On a mouse that keeps a DPI change with no save command (`can_keep_dpi_without_save`, and on a mouse no table
/// knows), a DPI change replaces stored settings that cannot be read back first, so it is sent only with `--yes`.
/// Checked after the mouse is looked up and before anything is sent.
fn require_dpi_yes(action: &MouseAction, protocol: Option<MouseProtocol>) -> Result<()> {
    let keeps_dpi = protocol.is_none_or(|protocol| protocol.can_keep_dpi_without_save());
    match action {
        MouseAction::Dpi { yes: false, .. } if keeps_dpi => Err(Error::InvalidConfig(
            "this mouse may store a DPI change with no save command: a wired Rival 3 Gen 2 keeps it after \
             unplugging, in place of the stages it had, which cannot be read back first (other models untested). \
             Nothing was sent; pass --yes to send it"
                .to_string(),
        )),
        _ => Ok(()),
    }
}

/// `--preset` takes one value and a preset the model table lists. Checked before the `--yes` gate and before the
/// mouse is opened.
fn check_dpi_preset(action: &MouseAction, protocol: Option<MouseProtocol>) -> Result<()> {
    let MouseAction::Dpi {
        values,
        preset: Some(preset),
        ..
    } = action
    else {
        return Ok(());
    };
    if values.len() != 1 {
        return Err(Error::InvalidConfig(
            "--preset takes one DPI value. Nothing was sent".to_string(),
        ));
    }
    let count = protocol.map_or(0, |protocol| protocol.dpi_preset_count());
    if *preset == 0 || *preset > count {
        return Err(Error::InvalidConfig(format!(
            "--preset {preset} is out of range: this mouse has {count} DPI preset(s) that opengg can set. Nothing was \
             sent"
        )));
    }
    Ok(())
}

pub(crate) fn cmd_mouse(manager: &DeviceManager, action: MouseAction) -> Result<()> {
    require_save_yes(&action)?;
    let mouse_info = manager
        .first_device_of_type(DeviceType::Mouse)
        .ok_or_else(|| Error::Other("No supported mouse found".to_string()))?;

    println!("Using mouse: {}", mouse_info.name);
    let protocol = mouse_protocol_for(mouse_info.product_id);
    // The preset first, so a mouse that cannot take it says so before it asks for --yes.
    check_dpi_preset(&action, protocol)?;
    require_dpi_yes(&action, protocol)?;
    if let Some(protocol) = protocol {
        eprintln!("{}", protocol.notice().yellow());
    }
    warn_if_gg_engine_running();

    let mut mouse = manager.open_mouse(mouse_info)?;
    mouse.initialize()?;

    match action {
        MouseAction::Status => match mouse.battery_level()? {
            Some(percent) => println!("Battery: {}%", percent),
            None => println!("Battery: unknown or not a wireless model"),
        },
        MouseAction::Dpi {
            values,
            preset: Some(preset),
            ..
        } => {
            // `check_dpi_preset` allowed one value and this preset before the mouse was opened.
            let [value] = values.as_slice() else {
                return Err(Error::InvalidConfig(
                    "--preset takes one DPI value. Nothing was sent".to_string(),
                ));
            };
            mouse.set_dpi_preset(preset, *value)?;
            println!("DPI request sent ({value}, preset {preset}).");
        }
        MouseAction::Dpi { values, active, .. } => match values.as_slice() {
            [value] if active == 1 => {
                mouse.set_dpi(*value)?;
                if let Some(preset) = protocol.and_then(|protocol| protocol.dpi_preset()) {
                    println!("DPI request sent ({value}, preset {preset}).");
                } else {
                    println!("DPI request sent ({}).", value);
                }
            }
            _ => {
                let index = active_stage_index(active, values.len())?;
                mouse.set_dpi_stages(&values, index)?;
                let list = values.iter().map(u16::to_string).collect::<Vec<_>>().join(", ");
                println!("DPI stages request sent ({list}; stage {active} active).");
            }
        },
        MouseAction::PollRate { hz } => {
            mouse.set_poll_rate(hz)?;
            println!("Polling rate request sent ({} Hz).", hz);
        }
        MouseAction::Color { color, zone: None } => {
            mouse.set_color(require_color(&color)?)?;
            println!("Colour request sent ({}).", color);
        }
        MouseAction::Color {
            color,
            zone: Some(zone),
        } => {
            let zones = protocol.map_or(0, |protocol| protocol.zone_count());
            mouse.set_zone_color(zone_index(zone, zones)?, require_color(&color)?)?;
            println!("Colour request sent for zone {zone} of {zones} ({color}).");
        }
        MouseAction::Save { .. } => {
            // The capability is checked before anything is sent.
            if !protocol.is_some_and(|protocol| protocol.can_save_settings()) {
                return Err(Error::InvalidConfig(format!(
                    "saving the settings to on-board memory is not supported on {}; nothing was sent",
                    mouse_info.name
                )));
            }
            mouse.save_settings()?;
            println!("Save request sent: the mouse writes its running settings to on-board memory.");
        }
        MouseAction::Info { poll_rate } => {
            println!("Model: {}", mouse_info.name);
            println!("USB id: {:04x}:{:04x}", mouse_info.vendor_id, mouse_info.product_id);
            // Support is checked here, before anything is sent, so a read or write failure below ends the command
            // with an error instead of a printed line.
            if protocol.is_some_and(|protocol| protocol.can_read_firmware()) {
                match mouse.firmware_version()? {
                    Some(version) => println!("Firmware: {version}"),
                    None => println!(
                        "Firmware: no version read (no reply, or a reply without one; `opengg --debug` logs what came back)"
                    ),
                }
            } else {
                println!(
                    "Firmware: not queried (opengg queries it only on wired Modern-family mice without a wireless mode)"
                );
            }
            if poll_rate {
                if protocol.is_some_and(|protocol| protocol.can_read_poll_rate()) {
                    match mouse.poll_rate_readback()? {
                        Some(PollRateReadback { reply, hz }) => {
                            match hz {
                                Some(hz) => {
                                    println!("Polling rate (read back, EXPERIMENTAL): {hz} Hz, from this reply:")
                                }
                                None => println!("Polling rate (read back, EXPERIMENTAL): not decoded, the reply:"),
                            }
                            print_report(&reply);
                        }
                        None => println!("Polling rate (read back, EXPERIMENTAL): no reply"),
                    }
                } else {
                    println!(
                        "Polling rate (read back, EXPERIMENTAL): not queried (opengg queries it only on wired \
                         Modern-family mice without a wireless mode)"
                    );
                }
            }
        }
    }
    if let Some(line) = acknowledgement_line(mouse.last_acknowledgements()) {
        println!("{line}");
    }

    Ok(())
}

/// [EXPERIMENTAL] How many frames of the setting just sent a wired mouse echoed, and their status bytes; `None` when
/// nothing was read (a 2.4 GHz receiver, a driver that reads no echo, such as the Rival 600, or no setting). A missing
/// echo is not an error: the frames were sent. Only status `00` has been seen (a wired Rival 3 Gen 2, in GG's capture
/// and from `opengg`), so the line reads no success or failure into it.
fn acknowledgement_line(acks: &[SettingAck]) -> Option<String> {
    if acks.is_empty() {
        return None;
    }
    let statuses: Vec<u8> = acks
        .iter()
        .filter_map(|ack| match ack {
            SettingAck::Echoed { status, .. } => Some(*status),
            SettingAck::NoReply => None,
        })
        .collect();
    let (frames, echoed) = (acks.len(), statuses.len());
    let detail = if echoed == 0 {
        " (the setting was sent all the same)".to_string()
    } else {
        let list = statuses
            .iter()
            .map(|status| format!("{status:02x}"))
            .collect::<Vec<_>>()
            .join(" ");
        let unknown = if statuses.iter().any(|status| *status != 0) {
            "; a status other than 00 has no known meaning"
        } else {
            ""
        };
        format!(", status {list}{unknown}")
    };
    Some(format!(
        "Echo from the mouse (EXPERIMENTAL): {echoed} of {frames} frame(s) echoed{detail}."
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mouse_dpi_change_needs_yes_only_where_the_mouse_keeps_it() {
        use opengg::devices::product_ids::{RIVAL_3_GEN_2, RIVAL_600, RIVAL_600_DOTA_2};
        let dpi = |yes| MouseAction::Dpi {
            values: vec![400, 800],
            active: 1,
            preset: None,
            yes,
        };
        let keeps = mouse_protocol_for(RIVAL_3_GEN_2);
        let err = require_dpi_yes(&dpi(false), keeps).unwrap_err().to_string();
        assert!(err.contains("pass --yes") && err.contains("Nothing was sent"), "{err}");
        assert!(
            require_dpi_yes(&dpi(false), None).is_err(),
            "an unknown mouse needs --yes too"
        );
        assert!(require_dpi_yes(&dpi(true), keeps).is_ok());
        assert!(
            require_dpi_yes(&dpi(false), mouse_protocol_for(RIVAL_600)).is_ok(),
            "a mouse that drops DPI on a replug needs no --yes; its save has its own"
        );
        assert!(
            require_dpi_yes(&dpi(false), mouse_protocol_for(RIVAL_600_DOTA_2)).is_err(),
            "an untested model keeps the confirmation"
        );
        let preset = |values: Vec<u16>, preset, yes| MouseAction::Dpi {
            values,
            active: 1,
            preset: Some(preset),
            yes,
        };
        assert!(
            require_dpi_yes(&preset(vec![800], 2, false), mouse_protocol_for(RIVAL_600_DOTA_2)).is_err(),
            "the --preset form goes through the same gate"
        );
        assert!(
            require_dpi_yes(&preset(vec![800], 2, false), mouse_protocol_for(RIVAL_600)).is_ok(),
            "preset 2 drops a change without a save on the 0x1724, so it needs no --yes"
        );
        let rival = mouse_protocol_for(RIVAL_600);
        assert!(check_dpi_preset(&preset(vec![800], 2, false), rival).is_ok());
        for (values, n, protocol) in [
            (vec![800, 1600], 1, rival),
            (vec![800], 0, rival),
            (vec![800], 3, rival),
            (vec![800], 1, keeps),
            (vec![800], 1, None),
        ] {
            let err = check_dpi_preset(&preset(values, n, true), protocol)
                .unwrap_err()
                .to_string();
            assert!(err.contains("Nothing was sent"), "{err}");
        }
        assert!(
            check_dpi_preset(&dpi(false), keeps).is_ok(),
            "no --preset, nothing to check"
        );
        let err = check_dpi_preset(&preset(vec![800], 1, false), keeps)
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("out of range"),
            "the preset error comes first, without --yes: {err}"
        );
        assert!(require_dpi_yes(&MouseAction::PollRate { hz: 125 }, keeps).is_ok());
        assert!(require_save_yes(&MouseAction::Status).is_ok());
        let err = require_save_yes(&MouseAction::Save { yes: false })
            .unwrap_err()
            .to_string();
        assert!(err.contains("pass --yes") && err.contains("Nothing was sent"), "{err}");
        assert!(require_save_yes(&MouseAction::Save { yes: true }).is_ok());
    }

    #[test]
    fn mouse_acknowledgements_are_summarised_per_frame() {
        let echoed = |status| SettingAck::Echoed { opcode: 0x21, status };
        assert_eq!(acknowledgement_line(&[]), None);
        assert_eq!(
            acknowledgement_line(&[echoed(0), echoed(0), echoed(0)]).as_deref(),
            Some("Echo from the mouse (EXPERIMENTAL): 3 of 3 frame(s) echoed, status 00 00 00.")
        );
        assert_eq!(
            acknowledgement_line(&[echoed(0), SettingAck::NoReply, echoed(1)]).as_deref(),
            Some(
                "Echo from the mouse (EXPERIMENTAL): 2 of 3 frame(s) echoed, status 00 01; a status other than 00 has \
                 no known meaning."
            )
        );
        assert_eq!(
            acknowledgement_line(&[SettingAck::NoReply]).as_deref(),
            Some("Echo from the mouse (EXPERIMENTAL): 0 of 1 frame(s) echoed (the setting was sent all the same).")
        );
    }
}
