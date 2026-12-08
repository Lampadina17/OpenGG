//! [EXPERIMENTAL] The Apex Pro 2024 canary sequence, shared by the CLI and the window.
//!
//! Every check lives in [`crate::devices::keyboards::apex_pro::gen3::editor`]; this module only orders the transfers around them: read the
//! slots twice, write the checked plan, let the firmware settle, read back until two consecutive reads equal
//! the image sent, keep everything in a journal, and deploy only what a journal allows. The caller holds the
//! keyboard's on-board transaction for the whole sequence. `log` receives one line per step.
//!
//! Hardware history (2026-12-05, firmware 4.16.8): identity and RShift → PrtSc canaries on Config 5 verified
//! and deployed; a read-back taken straight behind the commit once came back torn, hence the settle time and
//! the two-consecutive-reads rule.

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::devices::keyboards::Keyboard;
use crate::devices::keyboards::apex_pro::gen3::editor::{
    self as canary, CANARY_FIRMWARE, CanaryPlan, CanaryRecord, Journal, REGION_PULLS, read_region, read_twice,
};
use crate::devices::keyboards::backup::sha256_hex;
use crate::devices::keyboards::protocol::macho::profile::WriteStats;
use crate::error::{Error, Result};

/// Wait between the commit and the first read-back.
pub const SETTLE_AFTER_COMMIT_MS: u64 = 1_000;
/// Wait between two read-backs.
pub const BETWEEN_VERIFY_READS_MS: u64 = 250;
/// Read-backs tried before a write is reported unverified.
pub const MAX_VERIFY_READS: usize = 6;

/// What a write left behind.
#[derive(Debug, Clone)]
pub struct WriteOutcome {
    pub journal: PathBuf,
    pub stats: WriteStats,
    /// `Ok` once two consecutive read-backs equal the image sent; otherwise what the reads found.
    pub verified: std::result::Result<(), String>,
}

/// Write a checked plan, then verify it by read-back. Never deploys.
///
/// `active_region` is the region of the running slot, read twice by the caller: the journal keeps its hash so
/// the keyboard can be switched back to it.
///
/// # Errors
///
/// File and transfer errors. A write that stops part-way is an error naming the journal; the slot is then in
/// an unknown state and is not deployed.
pub async fn write_and_verify(
    keyboard: &dyn Keyboard,
    plan: &CanaryPlan,
    active_region: &[u8],
    journal_parent: &Path,
    log: &mut dyn FnMut(String),
) -> Result<WriteOutcome> {
    let mut record = CanaryRecord::new(plan, CANARY_FIRMWARE, active_region);
    let journal = Journal::create(journal_parent, plan, &record)?;
    log(format!("journal: {}", journal.dir().display()));
    let frames = plan.write_plan()?.frames.len();
    log(format!(
        "writing config {} ({frames} frames, no deploy)",
        plan.slot() + 1
    ));

    let stats = match keyboard.canary_write_onboard(plan).await {
        Ok(stats) => stats,
        Err(error) => {
            record.events.push(format!("write failed: {error}"));
            journal.save(&record)?;
            return Err(Error::DeviceCommunication(format!(
                "the write stopped: {error}. Config {} is in an unknown state and is NOT deployed; the keyboard \
                 keeps running config {}. Journal: {}",
                plan.slot() + 1,
                plan.active() + 1,
                journal.dir().display()
            )));
        }
    };
    record.events.push(format!(
        "written: {} frames, {} bytes, {} pushes, {} answers",
        stats.frames_sent, stats.bytes_written, stats.pushes, stats.acks
    ));
    journal.save(&record)?;
    log(format!(
        "sent {} frames, {} bytes, {} pushes; {} answers with status 01",
        stats.frames_sent, stats.bytes_written, stats.pushes, stats.acks
    ));

    // The firmware keeps working on the slot after the commit; a read straight behind it was seen to return a
    // torn region. Let it settle before the first read-back.
    std::thread::sleep(Duration::from_millis(SETTLE_AFTER_COMMIT_MS));
    let verified = verify_slot(keyboard, &journal, &mut record, plan.image(), plan.slot(), log).await?;
    Ok(WriteOutcome {
        journal: journal.dir().to_path_buf(),
        stats,
        verified,
    })
}

/// Read the slot until two consecutive reads both equal `sent`, at most [`MAX_VERIFY_READS`] times, keeping
/// every read in the journal and marking the record verified on success. Read-only.
///
/// # Errors
///
/// File and transfer errors; whether the slot verified is the inner result.
pub async fn verify_slot(
    keyboard: &dyn Keyboard,
    journal: &Journal,
    record: &mut CanaryRecord,
    sent: &[u8],
    slot: u8,
    log: &mut dyn FnMut(String),
) -> Result<std::result::Result<(), String>> {
    log(format!(
        "reading config {} back (two consecutive matching reads needed, at most {MAX_VERIFY_READS})",
        slot + 1
    ));
    let mut good_in_a_row = 0;
    let mut outcomes = Vec::new();
    for n in 1..=MAX_VERIFY_READS {
        if n > 1 {
            std::thread::sleep(Duration::from_millis(BETWEEN_VERIFY_READS_MS));
        }
        let read = keyboard.read_onboard_profile_region(slot, REGION_PULLS).await?;
        let path = journal.save_readback(&read.data)?;
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        match canary::matches_sent(sent, slot, &read) {
            Ok(()) => {
                good_in_a_row += 1;
                log(format!("read {n}: equal to the image sent ({name})"));
                outcomes.push(format!("{name}: equal"));
            }
            Err(error) => {
                good_in_a_row = 0;
                log(format!("read {n}: {error} ({name}, sha256 {})", sha256_hex(&read.data)));
                outcomes.push(format!("{name}: {error}"));
            }
        }
        if good_in_a_row == 2 {
            record.verified = true;
            record.events.push(format!(
                "verified: two consecutive read-backs equal the image sent ({})",
                outcomes.join("; ")
            ));
            journal.save(record)?;
            log(format!(
                "VERIFIED: two consecutive reads equal all {} bytes sent",
                sent.len()
            ));
            return Ok(Ok(()));
        }
    }
    let summary = outcomes.join("; ");
    record.events.push(format!("not verified: {summary}"));
    journal.save(record)?;
    Ok(Err(summary))
}

/// Read back the slot of an existing journal. Read-only.
///
/// # Errors
///
/// As [`verify_slot`], and a journal that cannot be loaded or whose image does not match its record.
pub async fn verify_journal(
    keyboard: &dyn Keyboard,
    dir: &Path,
    log: &mut dyn FnMut(String),
) -> Result<(CanaryRecord, std::result::Result<(), String>)> {
    let journal = Journal::open(dir);
    let mut record = journal.load()?;
    let sent = journal.sent_image(&record)?;
    record.events.push("verify requested".to_string());
    let slot = record.slot;
    let verified = verify_slot(keyboard, &journal, &mut record, &sent, slot, log).await?;
    Ok((record, verified))
}

/// Deploy `slot` when the journal allows it (see [`canary::deploy_proof`]): its verified canary slot or the slot
/// that was running, holding exactly the bytes the journal recorded.
///
/// # Errors
///
/// The refusals of the proof, and file and transfer errors.
pub async fn activate(keyboard: &dyn Keyboard, dir: &Path, slot: u8, log: &mut dyn FnMut(String)) -> Result<()> {
    let journal = Journal::open(dir);
    let mut record = journal.load()?;
    log(format!(
        "reading config {} twice to compare it with the journal",
        slot + 1
    ));
    let (first, second) = read_twice(keyboard, slot).await?;
    let proof = canary::deploy_proof(&record, slot, &first, &second)?;
    log(format!(
        "config {} holds the bytes the journal recorded: deploying it",
        slot + 1
    ));
    keyboard.canary_deploy_onboard(&proof).await?;
    record.events.push(format!("deployed slot {slot}"));
    journal.save(&record)?;
    log(format!("config {} deployed: the keyboard now runs it", slot + 1));
    Ok(())
}

/// Switch the keyboard to `slot` when two fresh reads of it hold a valid region (see [`canary::switch_proof`]).
/// Returns the region the keyboard now runs.
///
/// # Errors
///
/// An invalid or unstable slot (nothing is sent then), and transfer errors.
pub async fn switch_to(keyboard: &dyn Keyboard, slot: u8, log: &mut dyn FnMut(String)) -> Result<Vec<u8>> {
    let (first, second) = read_twice(keyboard, slot).await?;
    let proof = canary::switch_proof(&first, &second, slot).map_err(|error| {
        Error::Profile(format!(
            "config {} is not a valid profile, so it is not loaded: {error}",
            slot + 1
        ))
    })?;
    keyboard.canary_deploy_onboard(&proof).await?;
    log(format!("config {} loaded", slot + 1));
    Ok(first.data)
}

/// What a write to the config in use left behind.
#[derive(Debug, Clone)]
pub struct InPlaceOutcome {
    pub write: WriteOutcome,
    /// The config the keyboard ran while `slot` was written (0-based).
    pub parked: u8,
    /// Whether the keyboard runs the written slot again: only after it verified.
    pub back: bool,
}

/// Write `change` to `slot`, the config the keyboard is meant to run, without ever writing the slot the
/// firmware runs: the keyboard is first switched to another valid slot, `slot` is written and verified, and only
/// a verified `slot` is loaded again. A write that does not verify leaves the keyboard on the other slot.
///
/// `expected` is the hash of the region the caller showed: a slot that changed since is refused before
/// anything is sent.
///
/// # Errors
///
/// A slot that changed or that the change does not apply to, no other valid slot to run meanwhile, file and
/// transfer errors.
pub async fn write_in_place(
    keyboard: &dyn Keyboard,
    slot: u8,
    configs: u8,
    expected: &str,
    change: canary::CanaryChange,
    journal_parent: &Path,
    log: &mut dyn FnMut(String),
) -> Result<InPlaceOutcome> {
    let (first, second) = read_twice(keyboard, slot).await?;
    let current = canary::reproduced_region(&first, &second, slot)?;
    if sha256_hex(current) != expected {
        return Err(Error::Profile(format!(
            "config {} changed since it was read: read it again before writing",
            slot + 1
        )));
    }

    // Another slot the keyboard can run while this one is written: the first that reads valid.
    let mut parking = None;
    for other in (0..configs).filter(|other| *other != slot) {
        match read_region(keyboard, other).await {
            Ok(region) => {
                parking = Some((other, region));
                break;
            }
            Err(error) => log(format!("config {} cannot stand in: {error}", other + 1)),
        }
    }
    let (parked, _) = parking.ok_or_else(|| {
        Error::Profile("no other config holds a valid profile to run while this one is written".to_string())
    })?;

    // Built before anything is sent: a change that does not apply stops here, with the keyboard untouched.
    let plan = canary::plan(&first, &second, slot, parked, change)?;
    log(format!(
        "running config {} while config {} is written",
        parked + 1,
        slot + 1
    ));
    let parked_region = switch_to(keyboard, parked, log).await?;
    let write = write_and_verify(keyboard, &plan, &parked_region, journal_parent, log).await?;
    let back = write.verified.is_ok();
    if back {
        activate(keyboard, &write.journal, slot, log).await?;
    } else {
        log(format!(
            "config {} did not verify: the keyboard stays on config {}",
            slot + 1,
            parked + 1
        ));
    }
    Ok(InPlaceOutcome { write, parked, back })
}
