//! The Keybind page of the Apex Pro 2024: read the base-layer bindings of one on-board config, write a set of
//! changes to a config that is not running, verify it by read-back and switch the keyboard to it (or back).
//! Every other keyboard gets no Keybind page: its profile writes are not tested.
//!
//! Every check lives in [`crate::devices::keyboards::apex_pro::gen3::editor`] and the sequence in
//! [`crate::devices::keyboards::apex_pro::gen3::session`]: the page uses exactly what the CLI canary uses, which is what
//! was verified on hardware.

use serde::Deserialize;
use serde_json::{Value, json};
use tauri::State;

use super::AppState;
use super::blocking::blocking as transfer;
use crate::devices::keyboards::Keyboard;
use crate::devices::keyboards::apex_pro::gen3::editor::{self as canary, CANARY_FIRMWARE};
use crate::devices::keyboards::backup::sha256_hex;
use crate::devices::product_ids::APEX_PRO_2024;

/// The keyboard of the page: the Apex Pro 2024, and nothing else.
fn keyboard(state: &AppState) -> Result<Box<dyn Keyboard>, String> {
    let product_id = super::keyboard_product_id(state).ok_or("No keyboard is connected")?;
    if product_id != APEX_PRO_2024 {
        return Err("Remapping is available on the Apex Pro 2024 (0x1640) only".to_string());
    }
    let mut manager = state.manager.lock().map_err(|_| "the device manager is busy")?;
    manager.refresh().map_err(|e| e.to_string())?;
    let candidates: Vec<_> = manager
        .keyboards()
        .into_iter()
        .filter(|info| info.product_id == product_id)
        .collect();
    match candidates.as_slice() {
        [info] => manager.open_keyboard(info).map_err(|e| e.to_string()),
        _ => Err(format!(
            "Expected exactly one keyboard with PID 0x{product_id:04X}, found {}; disconnect other identical boards",
            candidates.len()
        )),
    }
}

fn slot_of(keyboard: &dyn Keyboard, config: u8) -> Result<u8, String> {
    keyboard
        .onboard_codec()
        .ok_or("the keyboard does not answer the on-board profile protocol")?
        .slot_for_config(config)
        .map_err(|e| e.to_string())
}

/// What the page can do in this build, and the keys a key can be bound to.
#[tauri::command]
pub fn keymap_info(state: State<'_, AppState>) -> Value {
    let product_id = super::keyboard_product_id(&state);
    let targets: Vec<Value> = super::tables::named_keys()
        .into_iter()
        .filter(|(code, _)| canary::is_normal_key(*code))
        .map(|(code, name)| json!({ "hid": code, "name": name }))
        .collect();
    json!({
        "supported": product_id == Some(APEX_PRO_2024),
        "write": product_id == Some(APEX_PRO_2024),
        "firmware": CANARY_FIRMWARE,
        "configs": 5,
        "targets": targets,
        // The media keys a META action can send.
        "media": canary::MEDIA_CODES
            .iter()
            .map(|code| json!({ "code": code, "name": media_label(*code) }))
            .collect::<Vec<Value>>(),
    })
}

/// Read the base-layer bindings of one config. Read-only: the slot is read twice and must reproduce, with
/// schema `0x000F` and a valid CRC, on firmware 4.16.8.
#[tauri::command]
pub async fn keymap_read(state: State<'_, AppState>, config: u8) -> Result<Value, String> {
    let keyboard = keyboard(&state)?;
    let slot = slot_of(keyboard.as_ref(), config)?;
    transfer(move || async move {
        let _transaction = keyboard.begin_onboard_transaction().map_err(|e| e.to_string())?;
        let layout = board_layout(keyboard.as_ref());
        let (first, second) = canary::read_twice(keyboard.as_ref(), slot)
            .await
            .map_err(|e| e.to_string())?;
        let region = canary::reproduced_region(&first, &second, slot).map_err(|e| e.to_string())?;
        config_answer(config, region, layout)
    })
    .await
}

/// One binding the page asks for.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Remap {
    pub from: u8,
    pub to: u8,
}

/// One actuation point the page asks for, in tenths of a millimetre (1..=40), as GG's slider.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct ActuationPoint {
    pub hid: u8,
    pub tenths_mm: u16,
}

/// GG's raw values for an actuation point, from GG's own table.
fn actuation_set(point: ActuationPoint) -> Result<canary::ActuationSet, String> {
    let (actuation, reset) = gg_step(point.tenths_mm)?;
    Ok(canary::ActuationSet {
        hid: point.hid,
        actuation,
        reset,
    })
}

/// GG's raw (fire, reset) for a distance in tenths of a millimetre: the same table for both actuation points.
fn gg_step(tenths_mm: u16) -> Result<(u8, u8), String> {
    let table = super::actuation::Table::for_product(APEX_PRO_2024).ok_or("no actuation table for this keyboard")?;
    let step = table
        .step_at(tenths_mm)
        .ok_or_else(|| format!("{tenths_mm} tenths of a millimetre is not one of GG's steps"))?;
    Ok((step.actuation, step.reset))
}

/// One dual binding the page asks for: a new action, a new second point, or both.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct DualPoint {
    pub hid: u8,
    #[serde(default)]
    pub action: Option<canary::MetaAction>,
    /// The new second point in tenths of a millimetre, `0` for none; absent keeps it.
    #[serde(default)]
    pub tenths_mm: Option<u16>,
}

const fn schema_off() -> u8 {
    crate::devices::keyboards::apex_pro::gen3::schema_f::SECOND_ACTUATION_OFF
}

fn dual_set(dual: DualPoint) -> Result<canary::DualSet, String> {
    Ok(canary::DualSet {
        hid: dual.hid,
        action: dual.action,
        point: match dual.tenths_mm {
            None => None,
            Some(0) => Some((schema_off(), schema_off())),
            Some(tenths) => Some(gg_step(tenths)?),
        },
    })
}

/// Write `remaps` to `config`, the config the keyboard is meant to run, and load it again once it verifies.
/// The slot the firmware runs is never written: the keyboard runs another valid config meanwhile (see
/// [`crate::devices::keyboards::apex_pro::gen3::session::write_in_place`]).
///
/// `expected` is the hash of the region the page showed: a config that changed since it was read is refused.
#[tauri::command]
// Tauri passes each argument of the page by name: one per kind of change.
#[allow(clippy::too_many_arguments)]
pub async fn keymap_write(
    state: State<'_, AppState>,
    config: u8,
    expected: String,
    remaps: Vec<Remap>,
    meta: Option<Vec<canary::MetaRemap>>,
    actuation: Option<Vec<ActuationPoint>>,
    dual: Option<Vec<DualPoint>>,
    release: Option<Vec<canary::ReleaseSet>>,
) -> Result<Value, String> {
    use crate::devices::keyboards::apex_pro::gen3::editor::{CanaryChange, Journal, KeyRemap};
    use crate::devices::keyboards::apex_pro::gen3::session;

    let keyboard = keyboard(&state)?;
    let slot = slot_of(keyboard.as_ref(), config)?;
    let configs = keyboard.onboard_codec().map_or(5, |codec| codec.config_count());
    let keys = remaps.iter().map(|r| KeyRemap { from: r.from, to: r.to }).collect();
    let actuation = actuation
        .unwrap_or_default()
        .into_iter()
        .map(actuation_set)
        .collect::<Result<Vec<_>, _>>()?;
    let dual = dual
        .unwrap_or_default()
        .into_iter()
        .map(dual_set)
        .collect::<Result<Vec<_>, _>>()?;
    transfer(move || async move {
        let _transaction = keyboard.begin_onboard_transaction().map_err(|e| e.to_string())?;
        let layout = board_layout(keyboard.as_ref());
        let mut log = Vec::new();
        let outcome = session::write_in_place(
            keyboard.as_ref(),
            slot,
            configs,
            &expected,
            CanaryChange::Keys {
                base: keys,
                meta: meta.unwrap_or_default(),
                actuation,
                dual,
                release: release.unwrap_or_default(),
            },
            &Journal::default_parent(),
            &mut |line| log.push(line),
        )
        .await
        .map_err(|e| e.to_string())?;
        let journal = Journal::open(&outcome.write.journal);
        let image = journal
            .sent_image(&journal.load().map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        let mut answer = config_answer(config, &image, layout)?;
        answer["journal"] = json!(outcome.write.journal);
        answer["verified"] = json!(outcome.write.verified.is_ok());
        answer["problem"] = json!(outcome.write.verified.err());
        answer["running"] = json!(if outcome.back { config } else { outcome.parked + 1 });
        answer["log"] = json!(log);
        Ok(answer)
    })
    .await
}

/// Switch the keyboard to `config`, when it holds a valid profile (two agreeing reads, schema `0x000F`, valid
/// CRC): what the keyboard's own config key does. Returns its bindings, read on the way.
#[tauri::command]
pub async fn keymap_switch(state: State<'_, AppState>, config: u8) -> Result<Value, String> {
    use crate::devices::keyboards::apex_pro::gen3::session;

    let keyboard = keyboard(&state)?;
    let slot = slot_of(keyboard.as_ref(), config)?;
    transfer(move || async move {
        let _transaction = keyboard.begin_onboard_transaction().map_err(|e| e.to_string())?;
        let layout = board_layout(keyboard.as_ref());
        let region = session::switch_to(keyboard.as_ref(), slot, &mut |_| {})
            .await
            .map_err(|e| e.to_string())?;
        config_answer(config, &region, layout)
    })
    .await
}

/// What the page shows of a config: its hash (the page sends it back with a write, so a config that changed
/// since is refused), its base bindings and the other tabs.
fn config_answer(config: u8, region: &[u8], layout: Option<canary::BoardLayout>) -> Result<Value, String> {
    Ok(json!({
        "config": config,
        "sha256": sha256_hex(region),
        "keys": canary::base_bindings(region).map_err(|e| e.to_string())?,
        "features": features(region, layout.unwrap_or(canary::ANSI))?,
        // What the keyboard says it is (`f4`); null when it did not answer, and the page draws ANSI.
        "layout": layout.map(|layout| json!({
            "layout_id": layout.layout_id,
            "region_id": layout.region_id,
            "name": layout.name(),
        })),
    }))
}

/// The layout the keyboard reports, inside the caller's transaction. A keyboard that does not answer is drawn
/// as ANSI: the layout is what the page draws and what "every key" covers, never something written.
fn board_layout(keyboard: &dyn Keyboard) -> Option<canary::BoardLayout> {
    let layout = keyboard.board_layout().unwrap_or_else(|e| {
        tracing::debug!("layout query: {e}");
        None
    });
    match layout {
        Some(layout) => tracing::info!(
            "keyboard layout: {} (layout {}, region {})",
            layout.name(),
            layout.layout_id,
            layout.region_id
        ),
        None => tracing::info!("keyboard layout: no answer, drawn as ANSI"),
    }
    layout
}

/// The name of a media key.
fn media_label(code: u8) -> String {
    super::tables::media_name(code).map_or_else(|| format!("Media 0x{code:02X}"), str::to_string)
}

/// The name of a binding, as the page shows it.
fn binding_label(function: u8, codes: &[u8]) -> String {
    match function {
        0x00 => "Disabled".to_string(),
        0x51 => {
            let names: Vec<String> = codes
                .iter()
                .filter(|code| **code != 0)
                .map(|code| super::tables::key_name(*code).map_or_else(|| format!("0x{code:02X}"), str::to_string))
                .collect();
            names.join(" + ")
        }
        0x71 => format!("Macro {}", codes[2]),
        0x61 => media_label(codes[0]),
        0x62 => super::tables::META_CAP_LABELS
            .iter()
            .find(|(code, _)| *code == codes[0])
            .map_or_else(|| format!("Meta 0x{:02X}", codes[0]), |(_, name)| (*name).to_string()),
        _ => {
            let name = crate::devices::keyboards::protocol::macho::profile::function_name(function).replace('_', " ");
            let mut chars = name.chars();
            chars
                .next()
                .map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
        }
    }
}

/// The entries of a 5-byte mapping table, by key: what each key does on that layer.
fn layer(
    region: &[u8],
    table: usize,
    mappings: &[crate::devices::keyboards::protocol::macho::profile::KeyMapping],
) -> Vec<Value> {
    mappings
        .iter()
        .filter_map(|mapping| {
            let hid = mapping.hid_code?;
            let at = table + mapping.offset * 5;
            let codes = &region[at + 1..at + 5];
            Some(json!({
                "hid": hid,
                "function": mapping.function,
                "codes": codes,
                // Function 0 is "nothing", whatever codes GG left behind when it cleared the entry.
                "binding": if mapping.function == 0 { "none" } else { mapping.binding },
                "editable": canary::meta_entry_editable(&region[at..at + 5]),
                "label": binding_label(mapping.function, codes),
            }))
        })
        .collect()
}

/// Everything else the keys do in a config, beyond their base binding: the META layer, the actuation point
/// and how keys are released, the dual binding and the second actuation point. Read-only, decoded with GG's
/// own schema F layout from a region that already passed the canary's checks.
pub(crate) fn features(region: &[u8], layout: canary::BoardLayout) -> Result<Value, String> {
    use crate::devices::keyboards::apex_pro::gen3::schema_f::{self as schema, SECOND_MAPPING_OFFSET};

    let profile = schema::decode(region).map_err(|e| e.to_string())?;
    let pro = profile.pro.as_ref().ok_or("the region holds no Apex Pro settings")?;
    let table = super::actuation::Table::for_product(APEX_PRO_2024);
    let tenths = |reset: u8, actuation: u8| {
        table
            .as_ref()
            .and_then(|table| table.step_for(reset, actuation))
            .map(|step| step.tenths_mm)
    };
    let sensitivity = |hid: u8| {
        pro.rapid_trigger_sensitivity
            .keys
            .iter()
            .find(|key| key.hid == hid)
            .map(|key| key.sensitivity)
    };
    let actuation: Vec<Value> = pro
        .hall_thresholds
        .keys
        .iter()
        .map(|key| {
            let mode = pro
                .release_mode
                .keys
                .iter()
                .find(|m| m.hid == key.hid)
                .map_or(0, |m| m.mode);
            json!({
                "hid": key.hid,
                "reset": key.l,
                "actuation": key.h,
                "tenths_mm": tenths(key.l, key.h),
                "release_mode": mode,
                "release_name": schema::release_mode_name(mode),
                "rapid_trigger": sensitivity(key.hid),
                "editable": canary::actuation_index(key.hid).is_ok(),
                "in_all": layout.in_all(key.hid),
                // Rapid Trigger: GG writes it on LWin too, and its "every key" is the second point's (`RT.pcapng`).
                "release_editable": canary::second_point_index(key.hid).is_ok()
                    && (mode == schema::RELEASE_MODE_OFF || mode == schema::RELEASE_MODE_RAPID_TRIGGER),
                "release_in_all": layout.in_all_second(key.hid),
            })
        })
        .collect();
    let dual_actuation: Vec<Value> = pro
        .second_actuation_thresholds
        .keys
        .iter()
        .map(|key| {
            let off = key.h == schema::SECOND_ACTUATION_OFF;
            json!({
                "hid": key.hid,
                "reset": key.l,
                "actuation": key.h,
                "off": off,
                "tenths_mm": if off { None } else { tenths(key.l, key.h) },
                "editable": canary::second_point_index(key.hid).is_ok(),
                "in_all": layout.in_all_second(key.hid),
            })
        })
        .collect();
    Ok(json!({
        "meta": layer(region, schema::META_MAPPING_OFFSET, &profile.button_meta_mappings),
        "dual_binding": layer(region, SECOND_MAPPING_OFFSET, &pro.button_second_actuation_mappings)
            .into_iter()
            .map(|mut entry| {
                let hid = entry["hid"].as_u64().and_then(|hid| u8::try_from(hid).ok()).unwrap_or(0);
                entry["editable"] = json!(canary::dual_entry_offset(hid)
                    .is_ok_and(|at| canary::dual_entry_editable(&region[at..at + 5])));
                entry
            })
            .collect::<Vec<Value>>(),
        "actuation": {
            "per_key": pro.is_per_key_hall_sens != 0,
            "global_percent": pro.global_hall_sens_percent,
            "keys": actuation,
        },
        "dual_actuation": dual_actuation,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every slot of the real 2026-11-20 backup decodes into the five Keybind tabs, with keys named.
    #[test]
    #[ignore = "requires OPENGG_OFFLINE_BACKUP pointing to the five-slot 2026-11-20 backup"]
    fn real_backup_features_decode() {
        let directory = std::env::var_os("OPENGG_OFFLINE_BACKUP").expect("OPENGG_OFFLINE_BACKUP");
        for slot in 0..5 {
            let region = std::fs::read(std::path::Path::new(&directory).join(format!("slot{slot}.bin"))).unwrap();
            let base = canary::base_bindings(&region).unwrap();
            let value = features(&region, canary::ANSI).unwrap();
            let meta = value["meta"].as_array().unwrap();
            let dual = value["dual_binding"].as_array().unwrap();
            let actuation = value["actuation"]["keys"].as_array().unwrap();
            let second = value["dual_actuation"].as_array().unwrap();
            let named = actuation.iter().filter(|key| !key["tenths_mm"].is_null()).count();
            println!(
                "slot {slot}: base {} ({} editable), meta {} ({} custom), dual binding {} ({} custom), actuation {} \
                 ({named} with a distance, per-key {}), dual actuation {} ({} on)",
                base.len(),
                base.iter().filter(|key| key.editable).count(),
                meta.len(),
                meta.iter().filter(|key| key["binding"] == "custom").count(),
                dual.len(),
                dual.iter().filter(|key| key["binding"] == "custom").count(),
                actuation.len(),
                value["actuation"]["per_key"],
                second.len(),
                second.iter().filter(|key| key["off"] == false).count(),
            );
            for key in meta.iter().filter(|key| key["binding"] == "custom").take(4) {
                println!("  meta {} -> {}", key["hid"], key["label"]);
            }
            println!("  actuation sample: {}", actuation.first().unwrap());
            assert!(!meta.is_empty() && !actuation.is_empty());
        }
    }
}
