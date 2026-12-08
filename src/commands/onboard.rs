use opengg::devices::DeviceManager;
use opengg::devices::keyboards::Keyboard;
use opengg::devices::keyboards::onboard::OnboardProfileCodec;
use opengg::fs_utils::secure_write_async;
use opengg::{Error, Result};

use crate::cli::OnboardAction;

/// On-board profile commands of a keyboard's on-board protocol. The read collects a
/// profile, `decode` and `encode` work on files, `write` and `load` send frames: all of it runs through the
/// interfaces in src/devices/keyboards/onboard.rs and names no keyboard family - which family a device
/// speaks is what `Keyboard::onboard_codec` answers, and which one a file belongs to is what the codec
/// registry answers.
pub(crate) async fn cmd_onboard(mut manager: Option<&mut DeviceManager>, action: OnboardAction) -> Result<()> {
    use opengg::devices::keyboards::onboard::{self as onboard, codec_for_bytes, codec_for_json};

    match action {
        OnboardAction::Gen3Read(args) => cmd_gen3_read(manager, args).await?,
        OnboardAction::Read(args) => {
            let Some(manager) = manager.as_mut() else {
                return Err(Error::Other("the on-board profile read needs a device".to_string()));
            };
            let keyboard = select_onboard_keyboard(manager, args.device, "read")?;
            let _transaction = keyboard.begin_onboard_transaction()?;
            // The selection above picked a keyboard whose codec answers, so asking again cannot fail.
            let Some(codec) = keyboard.onboard_codec() else {
                return Err(Error::DeviceCommunication(
                    "the selected keyboard answers no on-board profile codec".to_string(),
                ));
            };
            // GG names its configs 1-5; the family codec maps that number to the slot it stores.
            let slot = codec.slot_for_config(args.profile)?;
            let label = onboard_device_label(keyboard.as_ref());
            println!("reading on the {label}");
            println!();

            if args.verify {
                let first = keyboard.read_onboard_profile(slot).await?;
                let second = keyboard.read_onboard_profile(slot).await?;
                for line in codec.image_lines(&first, &label) {
                    println!("{line}");
                }
                for line in codec.image_lines(&second, &label) {
                    println!("{line}");
                }
                match codec.diff(&first, &second) {
                    Some(offset) => {
                        println!("the two reads differ at profile byte {offset}: treat this pairing as unverified")
                    }
                    None => println!("the two reads agree on all {} profile bytes", first.data.len()),
                }
                let json = onboard_json_path(codec, args.out.as_deref(), &first.data, args.profile);
                let mut profile = codec.decode(&first.data)?;
                // A read's JSON names the keyboard it ran on; a file decode names none.
                first.stamp_identity(&mut profile);
                secure_write_async(json.clone(), codec.profile_json(&profile)?).await?;
                println!("JSON decode report of the first read written to {}", json.display());
                write_onboard_report(codec, args.report.as_ref(), &first).await?;
                if let Some(bin) = args.bin.as_ref() {
                    secure_write_async(bin.clone(), first.data.clone()).await?;
                    let second_path = bin.with_extension("second.bin");
                    secure_write_async(second_path.clone(), second.data.clone()).await?;
                    println!(
                        "both profile images written: {} and {}",
                        bin.display(),
                        second_path.display()
                    );
                    write_onboard_extra(bin, &first).await?;
                }
            } else {
                let image = keyboard.read_onboard_profile(slot).await?;
                for line in codec.image_lines(&image, &label) {
                    println!("{line}");
                }
                if args.hex {
                    print!("{}", codec.hex(&image.data, 0, image.data.len()));
                }
                let json = onboard_json_path(codec, args.out.as_deref(), &image.data, args.profile);
                let mut profile = codec.decode(&image.data)?;
                image.stamp_identity(&mut profile);
                secure_write_async(json.clone(), codec.profile_json(&profile)?).await?;
                println!("JSON decode report written to {}", json.display());
                write_onboard_report(codec, args.report.as_ref(), &image).await?;
                if let Some(bin) = args.bin.as_ref() {
                    secure_write_async(bin.clone(), image.data.clone()).await?;
                    println!("profile image written to {}", bin.display());
                    write_onboard_extra(bin, &image).await?;
                }
            }
        }

        OnboardAction::Backup(args) => {
            use opengg::devices::keyboards::backup;

            let Some(manager) = manager.as_mut() else {
                return Err(Error::Other("the on-board profile backup needs a device".to_string()));
            };
            let keyboard = select_onboard_keyboard(manager, args.device, "backup")?;
            let _transaction = keyboard.begin_onboard_transaction()?;
            let Some(codec) = keyboard.onboard_codec() else {
                return Err(Error::DeviceCommunication(
                    "the selected keyboard answers no on-board profile codec".to_string(),
                ));
            };
            let label = onboard_device_label(keyboard.as_ref());
            let product_id = keyboard.info().product_id;
            if product_id != opengg::devices::product_ids::APEX_PRO_2024 {
                return Err(Error::Profile(
                    "backup is restricted to Apex Pro 2024 (0x1640)".to_string(),
                ));
            }
            let product = keyboard.info().name.to_string();
            println!("backing up every slot of the {label}");
            println!();

            let mut slots: Vec<(u8, Vec<u8>)> = Vec::new();
            let mut firmware: Option<String> = None;
            for slot in 0..codec.config_count() {
                println!("config {} (slot {slot}): {} pulls of 1024 bytes", slot + 1, args.pulls);
                let image = keyboard.read_onboard_profile_region(slot, args.pulls).await?;
                image.validate_raw_record_coverage()?;
                if args.verify {
                    let second = keyboard.read_onboard_profile_region(slot, args.pulls).await?;
                    second.validate_raw_record_coverage()?;
                    if image.data != second.data {
                        return Err(Error::Profile(format!(
                            "slot {slot} was read twice and differs: refusing to write a \
                             torn backup"
                        )));
                    }
                    println!("  two independent reads agree on {} bytes", image.data.len());
                }
                firmware = firmware.or(image.firmware.clone());
                let entry = backup::classify(&image.data)?;
                println!(
                    "  {} bytes, schema 0x{:04X}, sha256 {}",
                    entry.bytes, entry.schema, entry.sha256
                );
                if entry.schema_f {
                    println!("  schema 0x000F checksum verified at 0x310C");
                }
                slots.push((slot, image.data));
            }

            let manifest = backup::manifest_of(product_id, &product, firmware.as_deref(), args.pulls, &slots)?;
            backup::write_backup(&args.out, &manifest, &slots)?;
            println!();
            println!("backup written to {}", args.out.display());
            println!(
                "manifest: {}, {} slot(s), product {product_id:04X}",
                backup::manifest_path(&args.out).display(),
                manifest.slots.len()
            );
            println!("the backup is off the device: a factory reset cannot erase it");
        }

        OnboardAction::Decode(args) => {
            let data = read_file(&args.file).await?;
            let codec = codec_for_bytes(&data).ok_or_else(no_family)?;
            println!("schema word: {:04X}", onboard::schema_of(&data));
            let profile = codec.decode(&data)?;
            for line in codec.profile_lines(&profile) {
                println!("{line}");
            }
            if args.hex {
                let from = args.hex_from;
                let to = (from + args.hex_len).min(data.len());
                print!("{}", codec.hex(&data, from, to));
            }
            let json = onboard_json_path(codec, args.out.as_deref(), &data, 1);
            secure_write_async(json.clone(), codec.profile_json(&profile)?).await?;
            println!("JSON decode report written to {}", json.display());
        }
        OnboardAction::Encode(args) => {
            let text = read_text(&args.file).await?;
            let codec = codec_for_json(&text).ok_or_else(no_family)?;
            let data = codec
                .encode_json(&text)
                .map_err(|e| Error::Other(format!("encode {}: {e}", args.file.display())))?;
            // Read the bytes back through the codec's decoder, so what is printed is what the file says,
            // not what the JSON claimed.
            let profile = codec.decode(&data)?;
            println!("{}", codec.summary_line(&profile));
            let out = args.out.unwrap_or_else(|| args.file.with_extension("bin"));
            secure_write_async(out.clone(), data.clone()).await?;
            println!(
                "profile bytes written to {} ({} bytes, checksum {:08X})",
                out.display(),
                data.len(),
                profile.crc_computed
            );
            if let Some(reference) = args.check.as_ref() {
                let wanted = read_file(reference).await?;
                for line in codec.check_lines(&data, &wanted, &reference.display().to_string()) {
                    println!("{line}");
                }
            }
            if args.hex {
                let from = args.hex_from;
                let to = (from + args.hex_len).min(data.len());
                print!("{}", codec.hex(&data, from, to));
            }
        }

        OnboardAction::Write(args) => {
            // The payload source: a decode report encoded here, or payload bytes taken as they are. Both
            // paths pick the family from the bytes' own schema word.
            let (file_codec, payload, source) = match args.bin.as_ref() {
                Some(path) => {
                    let bytes = read_file(path).await?;
                    let codec = codec_for_bytes(&bytes).ok_or_else(no_family)?;
                    (codec, bytes, path.display().to_string())
                }
                None => {
                    let path = args.file.as_ref().ok_or_else(|| {
                        Error::InvalidConfig("a write names a profile JSON, or payload bytes with --bin".to_string())
                    })?;
                    let text = read_text(path).await?;
                    let codec = codec_for_json(&text).ok_or_else(no_family)?;
                    let payload = codec
                        .encode_json(&text)
                        .map_err(|e| Error::Other(format!("encode {}: {e}", path.display())))?;
                    (codec, payload, path.display().to_string())
                }
            };

            let slot = file_codec.slot_for_config(args.profile)?;
            let plan = file_codec
                .write_plan(slot, &payload)
                .map_err(|e| Error::Other(format!("frame the write of {source}: {e}")))?;

            if args.dry_run {
                for line in file_codec.write_banner_lines() {
                    println!("{line}");
                }
                println!();
                for line in onboard::write_plan_lines(&plan) {
                    println!("{line}");
                }
                println!();
                println!(
                    "dry run: no keyboard was opened and nothing was sent; the plan of {} payload bytes is {} \
                     frames for slot {} (GG config {})",
                    payload.len(),
                    plan.frames.len(),
                    slot,
                    args.profile
                );
                return Ok(());
            }

            if !args.yes {
                return Err(Error::InvalidConfig(
                    "an on-board profile write rewrites the slot's stored profile: pass --yes to send it, or \
                     --dry-run to print the plan"
                        .to_string(),
                ));
            }

            let Some(manager) = manager.as_mut() else {
                return Err(Error::Other(
                    "an on-board profile write needs a keyboard: --dry-run prints the plan without one".to_string(),
                ));
            };
            let keyboard = select_onboard_keyboard(manager, args.device, "write")?;
            // The keyboard's own codec frames the write: geometry and file id come from the device the write
            // runs on, not from a codec picked off the payload's schema word.
            let codec = keyboard.onboard_codec().ok_or_else(|| {
                Error::DeviceCommunication(
                    "the selected keyboard answers no on-board profile codec: a write needs the keyboard's own \
                     family geometry"
                        .to_string(),
                )
            })?;
            if codec.family_name() != file_codec.family_name() {
                return Err(Error::InvalidConfig(format!(
                    "{} is a profile of {} ({} payload bytes, schema {:04X}); the selected keyboard speaks {} \
                     - write a profile of the keyboard's own family",
                    source,
                    file_codec.family_name(),
                    payload.len(),
                    onboard::schema_of(&payload),
                    codec.family_name()
                )));
            }
            let slot = codec.slot_for_config(args.profile)?;
            for line in codec.write_banner_lines() {
                println!("{line}");
            }
            println!();
            let plan = codec
                .write_plan(slot, &payload)
                .map_err(|e| Error::Other(format!("frame the write of {source}: {e}")))?;
            for line in onboard::write_plan_lines(&plan) {
                println!("{line}");
            }
            println!();

            let label = onboard_device_label(keyboard.as_ref());
            println!(
                "writing on the {label}: this rewrites the profile file of slot {slot} and makes the keyboard \
                 run that slot"
            );
            let stats = keyboard.write_onboard_profile(slot, &payload).await?;
            let planned = codec.write_stats(&plan);
            println!(
                "write finished: {} of {} frames sent, {} of {} payload bytes, {} of {} pushes, {} of {} \
                 answers read back",
                stats.frames_sent,
                planned.frames_sent,
                stats.bytes_written,
                planned.bytes_written,
                stats.pushes,
                planned.pushes,
                stats.acks,
                planned.acks
            );
            if stats != planned {
                println!("the write did not do every frame its plan listed: read the slot back before trusting it");
            }
            println!(
                "slot {slot} (GG config {}) written and deployed on the {label}",
                args.profile
            );
        }

        OnboardAction::Load(args) => {
            let Some(manager) = manager.as_mut() else {
                return Err(Error::Other("the on-board profile deploy needs a keyboard".to_string()));
            };
            let keyboard = select_onboard_keyboard(manager, args.device, "deploy")?;
            opengg::devices::keyboards::backup::ensure_deploy_allowed(keyboard.info().product_id)?;
            let Some(codec) = keyboard.onboard_codec() else {
                return Err(Error::DeviceCommunication(
                    "the selected keyboard answers no on-board profile codec".to_string(),
                ));
            };
            let slot = codec.slot_for_config(args.profile)?;
            let label = onboard_device_label(keyboard.as_ref());
            keyboard.load_onboard_profile(slot).await?;
            println!(
                "slot {slot} (GG config {}) deployed on the {label}: the keyboard now runs it",
                args.profile
            );
        }

        OnboardAction::Canary(action) => {
            let Some(manager) = manager.as_mut() else {
                return Err(Error::Other("the canary needs a keyboard".to_string()));
            };
            canary::run(manager, action).await?;
        }
    }

    Ok(())
}

/// [EXPERIMENTAL] The Apex Pro 2024 canary. Every check lives in
/// [`opengg::devices::keyboards::apex_pro::gen3::editor`]; this is the sequence and what it prints.
mod canary {
    use opengg::devices::DeviceManager;
    use opengg::devices::keyboards::Keyboard;
    use opengg::devices::keyboards::apex_pro::gen3::editor::{self as canary, CanaryChange, CanaryPlan, Journal};
    use opengg::devices::keyboards::apex_pro::gen3::session;
    use opengg::devices::keyboards::backup::sha256_hex;
    use opengg::devices::product_ids::APEX_PRO_2024;
    use opengg::{Error, Result};

    use crate::cli::{CanaryAction, CanaryWriteArgs};

    fn print(line: String) {
        println!("  {line}");
    }

    pub(super) async fn run(manager: &mut DeviceManager, action: CanaryAction) -> Result<()> {
        match action {
            CanaryAction::Identity(args) => write(manager, &args, CanaryChange::Identity).await,
            CanaryAction::Remap(args) => {
                let change = CanaryChange::Remap {
                    from: parse_key(&args.from)?,
                    to: parse_key(&args.to)?,
                };
                write(manager, &args.write, change).await
            }
            CanaryAction::Verify(args) => {
                let keyboard = open(manager, args.device)?;
                let _transaction = keyboard.begin_onboard_transaction()?;
                let (record, verified) = session::verify_journal(keyboard.as_ref(), &args.journal, &mut print).await?;
                let config = record.slot + 1;
                match verified {
                    Ok(()) => {
                        print_next(&args.journal, config, record.active + 1);
                        Ok(())
                    }
                    Err(summary) => Err(Error::Profile(format!(
                        "config {config} does not verify ({summary}); it is NOT deployed and must not be"
                    ))),
                }
            }
            CanaryAction::Load(args) => {
                let keyboard = open(manager, args.device)?;
                let _transaction = keyboard.begin_onboard_transaction()?;
                let slot = slot_of(keyboard.as_ref(), args.config)?;
                session::activate(keyboard.as_ref(), &args.journal, slot, &mut print).await
            }
        }
    }

    fn print_next(journal: &std::path::Path, config: u8, active: u8) {
        println!();
        println!("config {config} is written and NOT deployed. To try it, then go back:");
        for target in [config, active] {
            println!(
                "  opengg onboard canary load --journal \"{}\" --config {target}",
                journal.display()
            );
        }
    }

    async fn write(manager: &mut DeviceManager, args: &CanaryWriteArgs, change: CanaryChange) -> Result<()> {
        let keyboard = open(manager, args.device)?;
        let _transaction = keyboard.begin_onboard_transaction()?;
        let slot = slot_of(keyboard.as_ref(), args.config)?;
        let active = slot_of(keyboard.as_ref(), args.active)?;
        canary::ensure_target(slot, active)?;

        println!("reading config {} (running) twice", args.active);
        let active_region = canary::read_region(keyboard.as_ref(), active).await?;
        println!("  {} bytes, sha256 {}", active_region.len(), sha256_hex(&active_region));

        println!("reading config {} (target) twice", args.config);
        let (first, second) = canary::read_twice(keyboard.as_ref(), slot).await?;
        let plan = canary::plan(&first, &second, slot, active, change)?;
        print_plan(&plan, args);

        if !args.yes {
            println!();
            println!("dry run: the keyboard was read, nothing was written. Pass --yes to send the plan.");
            return Ok(());
        }

        let parent = args.journal_dir.clone().unwrap_or_else(Journal::default_parent);
        println!();
        let outcome = session::write_and_verify(keyboard.as_ref(), &plan, &active_region, &parent, &mut print).await?;
        match outcome.verified {
            Ok(()) => {
                print_next(&outcome.journal, args.config, args.active);
                Ok(())
            }
            Err(error) => Err(Error::Profile(format!(
                "the read-back does not verify: {error}. Config {} is NOT deployed and must not be; the                  keyboard keeps running config {}. Read-backs are kept in the journal: {}",
                args.config,
                args.active,
                outcome.journal.display()
            ))),
        }
    }

    fn print_plan(plan: &CanaryPlan, args: &CanaryWriteArgs) {
        println!();
        println!(
            "plan: config {} (slot {}), running config {} untouched",
            args.config,
            plan.slot(),
            args.active
        );
        if matches!(plan.change(), CanaryChange::Identity) {
            println!("  identity: the bytes read are written back unchanged");
        }
        for entry in plan.entries() {
            println!(
                "  {}: key {} -> {} (entry {:#06x}: {} -> {})",
                if entry.meta { "META" } else { "remap" },
                key_label(entry.hid),
                key_label(entry.after[1]),
                entry.offset,
                canary::hex(&entry.before),
                canary::hex(&entry.after)
            );
        }
        for point in plan.actuations() {
            println!(
                "  actuation: key {} fires/resets {}/{} -> {}/{} (analog index {})",
                key_label(point.hid),
                point.before.0,
                point.before.1,
                point.after.0,
                point.after.1,
                point.index
            );
        }
        let changed = plan.changed_offsets();
        println!(
            "  bytes that change: {} {}",
            changed.len(),
            changed
                .iter()
                .map(|o| format!("{o:#06x}"))
                .collect::<Vec<_>>()
                .join(" ")
        );
        println!("  read  sha256 {}", sha256_hex(plan.original()));
        println!("  write sha256 {}", sha256_hex(plan.image()));
    }

    fn open(manager: &mut DeviceManager, device: Option<u16>) -> Result<Box<dyn Keyboard>> {
        let keyboard = super::select_onboard_keyboard(manager, device.or(Some(APEX_PRO_2024)), "canary")?;
        if keyboard.info().product_id != APEX_PRO_2024 {
            return Err(Error::Profile(
                "the canary runs on the Apex Pro 2024 (0x1640) only".to_string(),
            ));
        }
        println!("keyboard: {}", super::onboard_device_label(keyboard.as_ref()));
        Ok(keyboard)
    }

    fn slot_of(keyboard: &dyn Keyboard, config: u8) -> Result<u8> {
        keyboard
            .onboard_codec()
            .ok_or_else(|| Error::DeviceCommunication("the keyboard answers no on-board codec".to_string()))?
            .slot_for_config(config)
    }

    /// A key as a HID usage: hex (`e5`, `0xE5`) or, with the window built in, its name (`RShft`).
    fn parse_key(text: &str) -> Result<u8> {
        let trimmed = text.trim();
        let digits = trimmed
            .strip_prefix("0x")
            .or_else(|| trimmed.strip_prefix("0X"))
            .unwrap_or(trimmed);
        if let Ok(code) = u8::from_str_radix(digits, 16) {
            return Ok(code);
        }
        #[cfg(feature = "gui")]
        if let Some((code, _)) = opengg::gui::tables::named_keys()
            .into_iter()
            .find(|(_, name)| name.eq_ignore_ascii_case(trimmed))
        {
            return Ok(code);
        }
        Err(Error::InvalidConfig(format!(
            "{text} is not a key: give its HID usage in hex (e5, 0x46) or its name (RShft, PrtSc)"
        )))
    }

    fn key_label(code: u8) -> String {
        #[cfg(feature = "gui")]
        if let Some((_, name)) = opengg::gui::tables::named_keys().into_iter().find(|(c, _)| *c == code) {
            return format!("{name} (0x{code:02X})");
        }
        format!("0x{code:02X}")
    }
}

/// The error every file-only on-board command answers when the build has no family codec registered.
fn no_family() -> Error {
    Error::Other("no on-board profile family is registered: decode and encode have nothing to read with".to_string())
}

/// Bytes of a profile file: `onboard decode`'s input, `onboard encode --check`'s target.
async fn read_file(path: &std::path::Path) -> Result<Vec<u8>> {
    tokio::fs::read(path)
        .await
        .map_err(|e| Error::Other(format!("read {}: {e}", path.display())))
}

/// Text of a profile JSON: `onboard encode`'s input.
async fn read_text(path: &std::path::Path) -> Result<String> {
    tokio::fs::read_to_string(path)
        .await
        .map_err(|e| Error::Other(format!("read {}: {e}", path.display())))
}

/// The keyboard an on-board command runs on: the selection the device manager makes, turned into the
/// messages the on-board commands answer with when it does not yield exactly one keyboard. `what` names the
/// command in those messages. Read, write and deploy all run on the keyboard's own handle, so all three use
/// this one selection.
fn select_onboard_keyboard(
    manager: &mut opengg::devices::discovery::DeviceManager,
    device: Option<u16>,
    what: &str,
) -> Result<Box<dyn Keyboard>> {
    use opengg::devices::discovery::OnboardKeyboard;

    match manager
        .open_onboard_keyboard(device)
        .map_err(|e| Error::Other(format!("select the on-board profile keyboard: {e}")))?
    {
        OnboardKeyboard::Keyboard(keyboard) => Ok(keyboard),
        OnboardKeyboard::NotFound { product_id } => Err(Error::DeviceNotFound(match product_id {
            Some(pid) => format!(
                "no keyboard with product ID {pid:04X} answers the on-board profile protocol: the {what} runs \
                 on a keyboard's own handle, only keyboards are candidates, and the only keyboard that answers \
                 the protocol is the Apex 7 (0x1612), the board it was measured on. `opengg devices` lists what \
                 was found; a keyboard listed there that cannot be opened is one whose control interface \
                 another program holds"
            ),
            None => format!(
                "no connected keyboard answers the on-board profile protocol: the {what} runs on a keyboard's \
                 own handle, and only keyboards are candidates (a mouse or a headset is not). A keyboard whose \
                 control interface is taken is not a candidate either: GG's engine (Windows), this crate's \
                 daemon, or an `onboard read` running elsewhere can hold it. Stop what holds it and retry"
            ),
        })),
        OnboardKeyboard::Ambiguous { keyboards } => {
            let listed = keyboards
                .iter()
                .map(|(pid, name)| format!("{name} ({pid:04X})"))
                .collect::<Vec<_>>()
                .join(", ");
            let advice = if keyboards.windows(2).all(|pair| pair[0].0 == pair[1].0) {
                "they share one product ID, which --device cannot tell apart: disconnect all but one"
            } else {
                "name one with --device <pid>"
            };
            Err(Error::InvalidConfig(format!(
                "more than one connected keyboard answers the on-board profile protocol: {listed} - {advice}"
            )))
        }
    }
}

/// Where a device-driven read ran: the keyboard's name and the collection the manager opened.
fn onboard_device_label(keyboard: &dyn Keyboard) -> String {
    format!("{} ({})", keyboard.info().name, keyboard.info().path)
}

/// Where an on-board dump is written: `--out` when given, otherwise the file name the family's codec
/// yields from the profile name inside the payload (`Config 1` -> `config_1.json`). `config` is GG's
/// config number, used only when the payload carries no name to build a file name from.
fn onboard_json_path(
    codec: &dyn OnboardProfileCodec,
    given: Option<&std::path::Path>,
    data: &[u8],
    config: u8,
) -> std::path::PathBuf {
    given.map_or_else(
        || std::path::PathBuf::from(codec.dump_name(data, config)),
        std::path::PathBuf::from,
    )
}

/// The region a read image carries behind its payload, written beside the image as `<out>.extra.bin`.
/// The read fills the whole profile region, and only the payload is decoded; this file is the rest of the
/// region, recorded for a read against GG's capture. Nothing in opengg decodes these bytes.
async fn write_onboard_extra(
    bin: &std::path::Path,
    image: &opengg::devices::keyboards::onboard::ProfileImage,
) -> Result<()> {
    let Some(region) = opengg::devices::keyboards::protocol::macho::profile::extra_region(&image.data) else {
        return Ok(());
    };
    let extra_path = bin.with_extension("extra.bin");
    secure_write_async(extra_path.clone(), image.data[region.offset..].to_vec()).await?;
    println!(
        "the {} bytes behind the payload written to {} (recorded, decoded by nothing)",
        region.len,
        extra_path.display()
    );
    Ok(())
}

/// The per-pull read record as the family codec writes it: chunk headers, framing stats, the image hash.
/// Capture diagnostics for comparing a read with GG's capture; the decoded profile is what `--out` writes.
async fn write_onboard_report(
    codec: &dyn OnboardProfileCodec,
    path: Option<&std::path::PathBuf>,
    image: &opengg::devices::keyboards::onboard::ProfileImage,
) -> Result<()> {
    let Some(path) = path else {
        return Ok(());
    };
    secure_write_async(path.to_path_buf(), codec.image_json(image)?).await?;
    println!("read record written to {}", path.display());
    Ok(())
}

/// [EXPERIMENTAL] Read-only Gen3 profile read of the wired Apex Pro TKL 2023 (`0x1628`), from GG's device spec via
/// upstream; tested upstream 2026-11-10 (firmware 1.19.7), not here.
async fn cmd_gen3_read(manager: Option<&mut DeviceManager>, args: crate::cli::OnboardGen3ReadArgs) -> Result<()> {
    use opengg::devices::hid_reports::{HidReportBuilder, PROFILE_CHUNK_REPORT_SIZE};
    use opengg::devices::keyboards::apex_pro::tkl_2023::caps::model_caps;
    use opengg::devices::keyboards::apex_pro::tkl_2023::gen3_read_requests;
    use opengg::devices::{DeviceType, HidDeviceType};

    let requests = gen3_read_requests(args.slot)?;
    if args.dry_run {
        let builder = HidReportBuilder::new(HidDeviceType::Keyboard);
        println!(
            "dry run, nothing sent: {} feature reports, each answered by a feature-report read",
            requests.len()
        );
        for request in requests {
            let mut buf = vec![0u8; PROFILE_CHUNK_REPORT_SIZE];
            let size = builder.build_report(request, &mut buf)?;
            super::actuation::print_report(&buf[..size]);
        }
        return Ok(());
    }

    let Some(manager) = manager else {
        return Err(Error::Other("the Gen3 profile read needs a device".to_string()));
    };
    let info = manager
        .devices_by_type(DeviceType::Keyboard)
        .into_iter()
        .find(|info| model_caps(info.product_id).is_some_and(|caps| caps.can_run_gen3_commands))
        .ok_or_else(|| {
            Error::DeviceNotFound("no keyboard that this command supports is connected (built for 0x1628)".to_string())
        })?;
    let mut keyboard = manager.open_keyboard(info)?;
    crate::warn_if_gg_engine_running();
    println!("reading slot {} on {} [read-only, EXPERIMENTAL]", args.slot, info.name);

    let read = keyboard.read_gen3_profile(args.slot)?;
    println!("firmware: {}", read.firmware.as_deref().unwrap_or("no answer"));
    println!("{} chunks, {} bytes", read.headers.len(), read.data.len());
    if let Some(first) = read.headers.first() {
        let same = read.headers.iter().all(|h| h == first);
        println!(
            "first reply header: {first:02x?}{}",
            if same { " (all equal)" } else { " (they differ)" }
        );
    }
    println!(
        "checksum at offset 12320: {}",
        if read.checksum_ok() {
            "matches"
        } else {
            "does NOT match"
        }
    );
    let bin = args
        .bin
        .unwrap_or_else(|| std::path::PathBuf::from(format!("apex-pro-tkl-2023-slot{}.bin", args.slot)));
    secure_write_async(bin.clone(), read.data).await?;
    println!("profile blob written to {}", bin.display());
    Ok(())
}
