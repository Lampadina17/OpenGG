//! On-board profile **backup and restore**, off the device.
//!
//! A backup is a directory of raw profile images plus a `manifest.json` that names, for every slot, the
//! file, its size and its SHA-256. The images are the bytes the read path pulled; nothing here decodes a
//! payload, because a wrong decode is worse than a refusal (the schema `0x000F` layout is documented but
//! the decode path does not implement it).
//!
//! The restore side is fail-closed on purpose:
//!
//! 1. the manifest must be one this module wrote (`format`), and every file it names must be a plain file
//!    name - no path separators, and the joined path must stay inside the backup directory;
//! 2. every file's length and SHA-256 must match the manifest;
//! 3. the image must carry a schema word the manifest recorded, and a `0x000F` image must pass the
//!    CRC-32/MPEG-2 check at [`APEX_PRO_2024_CHECKSUM_OFFSET`];
//! 4. only then may a caller hand the bytes to a write path.
//!
//! Reading is what this module is for; it names no device opcode and sends nothing.

use std::path::{Path, PathBuf};

use chrono::Utc;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::protocol::macho::profile::{
    APEX_PRO_2024_CHECKSUM_OFFSET, APEX_PRO_2024_PAYLOAD_LEN, MAX_PROFILE_INDEX, PROFILE_REGION_BYTES,
    compute_checksum, schema_of,
};
use crate::error::{Error, Result};

/// Format tag written into every manifest. A manifest of another format is refused, not guessed at.
pub const BACKUP_FORMAT: &str = "opengg-onboard-backup/1";
/// File name of the manifest inside a backup directory.
pub const MANIFEST_NAME: &str = "manifest.json";
/// Detect accidental corruption of the manifest itself (not an authenticity signature).
pub const MANIFEST_HASH_NAME: &str = "manifest.sha256";
/// Must remain false until an explicitly authorized hardware canary qualifies the recovery writer.
pub const RESTORE_HARDWARE_QUALIFIED: bool = false;

/// Recovery deploy is not authorized merely by a CRC or by flipping the qualification flag.
/// This is the common gate for GUI, CLI and direct Keyboard callers.
pub fn ensure_deploy_allowed(product_id: u16) -> Result<()> {
    if product_id == crate::devices::product_ids::APEX_PRO_2024 {
        return Err(Error::Profile(
            "Apex Pro 2024 deploy is disabled: no qualified recovery/canary authorization exists".to_string(),
        ));
    }
    Ok(())
}

/// Active and boot slots are separate facts. An unknown slot or missing canary
/// is a refusal, never slot zero by default. No current code establishes these
/// hardware facts, so the executor supplies None/None/false.
pub fn ensure_recovery_target(target: u8, active: Option<u8>, boot: Option<u8>, canary_verified: bool) -> Result<()> {
    super::protocol::macho::profile::validate_profile(target)?;
    let active = active.ok_or_else(|| Error::Profile("active slot is unknown; erase refused".to_string()))?;
    super::protocol::macho::profile::validate_profile(active)?;
    let boot = boot.ok_or_else(|| Error::Profile("boot slot is unknown; erase refused".to_string()))?;
    super::protocol::macho::profile::validate_profile(boot)?;
    if active == target {
        return Err(Error::Profile("refusing to erase the active slot".to_string()));
    }
    if boot == target {
        return Err(Error::Profile("refusing to erase the boot slot".to_string()));
    }
    if !canary_verified {
        return Err(Error::Profile(
            "recovery writer has no verified canary; erase refused".to_string(),
        ));
    }
    Ok(())
}

/// One slot in a backup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlotEntry {
    /// GG's config number, 1-based (`Config 1` is `1`).
    pub config: u8,
    /// 0-based slot the read ran on.
    pub slot: u8,
    /// Plain file name inside the backup directory.
    pub file: String,
    /// Size of the file, in bytes.
    pub bytes: usize,
    /// SHA-256 of the file, lowercase hex.
    pub sha256: String,
    /// Schema word at payload offset 0 (`0` for a slot with no saved profile).
    pub schema: u16,
    /// Whether the image carries the observed Apex Pro 2024 schema `0x000F`.
    pub schema_f: bool,
    /// For a schema `0x000F` image: whether the CRC at `0x310C` matches. `None` for other schemas.
    pub crc_ok: Option<bool>,
}

/// Everything a backup directory carries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupManifest {
    /// Always [`BACKUP_FORMAT`].
    pub format: String,
    /// Seconds since the Unix epoch, UTC.
    pub created_unix: i64,
    /// USB product ID of the keyboard the images came from.
    pub product_id: u16,
    /// Model name the crate lists for that product ID.
    pub product: String,
    /// Firmware the `0x90` poll answered, when it answered.
    pub firmware: Option<String>,
    /// Pulls per slot the read ran.
    pub pulls_per_slot: usize,
    /// Bytes per slot (`pulls_per_slot * 1024`).
    pub bytes_per_slot: usize,
    /// The slots, lowest first.
    pub slots: Vec<SlotEntry>,
}

impl BackupManifest {
    /// Byte-for-byte JSON, ready to write.
    ///
    /// # Errors
    ///
    /// Propagates a serde failure.
    pub fn to_json(&self) -> Result<String> {
        serde_json::to_string_pretty(self).map_err(|e| Error::Other(format!("backup manifest: {e}")))
    }

    /// Parse a manifest and refuse one this module did not write.
    ///
    /// # Errors
    ///
    /// [`Error::Profile`] when the text is not a manifest of [`BACKUP_FORMAT`].
    pub fn from_json(text: &str) -> Result<Self> {
        let manifest: Self =
            serde_json::from_str(text).map_err(|e| Error::Profile(format!("backup manifest is not JSON: {e}")))?;
        if manifest.format != BACKUP_FORMAT {
            return Err(Error::Profile(format!(
                "backup manifest format is {:?}, this build writes {BACKUP_FORMAT:?}",
                manifest.format
            )));
        }
        Ok(manifest)
    }

    /// The slot entry of a 0-based slot, when the backup carries it.
    #[must_use]
    pub fn entry(&self, slot: u8) -> Option<&SlotEntry> {
        self.slots.iter().find(|entry| entry.slot == slot)
    }
}

/// A manifest together with the bytes of every slot it names, verified.
#[derive(Debug, Clone)]
pub struct LoadedBackup {
    /// The manifest, as read.
    pub manifest: BackupManifest,
    /// `(slot, bytes)` in manifest order.
    pub slots: Vec<(u8, Vec<u8>)>,
}

impl LoadedBackup {
    /// The bytes of one slot, when the backup carries it.
    #[must_use]
    pub fn slot(&self, slot: u8) -> Option<&[u8]> {
        self.slots
            .iter()
            .find(|(index, _)| *index == slot)
            .map(|(_, data)| data.as_slice())
    }
}

/// SHA-256 of `bytes`, lowercase hex.
#[must_use]
pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

/// File name a slot's image is written as. Fixed, so a backup directory lists its own files.
#[must_use]
pub fn slot_file_name(slot: u8) -> String {
    format!("slot{slot}.bin")
}

/// Path of the manifest inside a backup directory.
#[must_use]
pub fn manifest_path(dir: &Path) -> PathBuf {
    dir.join(MANIFEST_NAME)
}

/// Classify an image without decoding it.
///
/// # Errors
///
/// [`Error::Profile`] when the image is not a sequence of whole pulls, or claims to be the observed
/// Apex Pro 2024 schema and fails its own CRC.
pub fn classify(data: &[u8]) -> Result<SlotEntry> {
    if data.is_empty() || data.len() > PROFILE_REGION_BYTES || !data.len().is_multiple_of(1024) {
        return Err(Error::Profile(
            "backup image must contain 1..=40 complete read windows".to_string(),
        ));
    }
    let schema = schema_of(data);
    let schema_f = schema == 0x000F;
    let crc_ok = if schema_f {
        if data.len() < APEX_PRO_2024_PAYLOAD_LEN {
            return Err(Error::Profile(format!(
                "schema 0x000F image is {} bytes, the payload ends at {APEX_PRO_2024_PAYLOAD_LEN}",
                data.len()
            )));
        }
        let stored = u32::from_le_bytes([
            data[APEX_PRO_2024_CHECKSUM_OFFSET],
            data[APEX_PRO_2024_CHECKSUM_OFFSET + 1],
            data[APEX_PRO_2024_CHECKSUM_OFFSET + 2],
            data[APEX_PRO_2024_CHECKSUM_OFFSET + 3],
        ]);
        let computed = compute_checksum(&data[..APEX_PRO_2024_CHECKSUM_OFFSET]);
        if stored != computed {
            return Err(Error::Profile(format!(
                "schema 0x000F image checksum {stored:08X} does not match {computed:08X}"
            )));
        }
        Some(true)
    } else {
        None
    };
    Ok(SlotEntry {
        config: 0,
        slot: 0,
        file: String::new(),
        bytes: data.len(),
        sha256: sha256_hex(data),
        schema,
        schema_f,
        crc_ok,
    })
}

/// Verify that `data` is one slot's image of a backup: whole pulls, a schema the manifest recorded, and
/// the schema `0x000F` CRC when that is the schema.
///
/// # Errors
///
/// [`Error::Profile`] when any of those checks fails.
pub fn verify_image(data: &[u8], entry: &SlotEntry) -> Result<()> {
    if sha256_hex(data) != entry.sha256 {
        return Err(Error::Profile("backup image SHA-256 does not match".to_string()));
    }
    if data.len() != entry.bytes {
        return Err(Error::Profile(format!(
            "slot {} image is {} bytes, the manifest says {}",
            entry.slot,
            data.len(),
            entry.bytes
        )));
    }
    if !data
        .len()
        .is_multiple_of(super::protocol::macho::profile::DEVICE_RESOURCE_BUFFER_LEN)
    {
        return Err(Error::Profile(format!(
            "slot {} image is not a whole number of pulls",
            entry.slot
        )));
    }
    if schema_of(data) != entry.schema {
        return Err(Error::Profile(format!(
            "slot {} image carries schema 0x{:04X}, the manifest says 0x{:04X}",
            entry.slot,
            schema_of(data),
            entry.schema
        )));
    }
    let classified = classify(data)?;
    if classified.crc_ok != entry.crc_ok || classified.schema_f != entry.schema_f {
        return Err(Error::Profile(format!(
            "slot {} image checksum does not match the manifest record",
            entry.slot
        )));
    }
    Ok(())
}

/// Build a manifest from images the read path produced. `slots` is `(slot, bytes)`, any order.
///
/// # Errors
///
/// [`Error::Profile`] when a slot is out of range or an image fails [`classify`].
pub fn manifest_of(
    product_id: u16,
    product: &str,
    firmware: Option<&str>,
    pulls_per_slot: usize,
    slots: &[(u8, Vec<u8>)],
) -> Result<BackupManifest> {
    if !(1..=40).contains(&pulls_per_slot) {
        return Err(Error::Profile(format!(
            "a backup pulls 1..=40 windows per slot, not {pulls_per_slot}"
        )));
    }
    if slots.is_empty() {
        return Err(Error::Profile("a backup must contain at least one slot".to_string()));
    }
    let mut entries = Vec::with_capacity(slots.len());
    for (slot, data) in slots {
        if data.len() != pulls_per_slot * 1024 || entries.iter().any(|entry: &SlotEntry| entry.slot == *slot) {
            return Err(Error::Profile(
                "duplicate slot or inconsistent read geometry".to_string(),
            ));
        }
        if *slot > MAX_PROFILE_INDEX {
            return Err(Error::Profile(format!(
                "slot {slot} is above the highest slot {MAX_PROFILE_INDEX}"
            )));
        }
        let mut entry = classify(data)?;
        entry.config = slot + 1;
        entry.slot = *slot;
        entry.file = slot_file_name(*slot);
        entries.push(entry);
    }
    entries.sort_by_key(|entry| entry.slot);
    Ok(BackupManifest {
        format: BACKUP_FORMAT.to_string(),
        created_unix: Utc::now().timestamp(),
        product_id,
        product: product.to_string(),
        firmware: firmware.map(str::to_string),
        pulls_per_slot,
        bytes_per_slot: pulls_per_slot * super::protocol::macho::profile::DEVICE_RESOURCE_BUFFER_LEN,
        slots: entries,
    })
}

/// Write a backup directory: every image, then the manifest.
///
/// The manifest is written last, so a directory that carries one is a directory whose files were all
/// written. Files stay inside `dir`; a name that is not a plain file name is refused.
///
/// # Errors
///
/// Propagates the directory creation and the writes, and refuses a slot out of range.
pub fn write_backup(dir: &Path, manifest: &BackupManifest, slots: &[(u8, Vec<u8>)]) -> Result<()> {
    if manifest.format != BACKUP_FORMAT {
        return Err(Error::Profile(
            "refusing to write a manifest of another format".to_string(),
        ));
    }
    if dir.exists() && std::fs::read_dir(dir)?.next().is_some() {
        return Err(Error::Profile(
            "backup destination must be empty; existing backups are never overwritten".to_string(),
        ));
    }
    std::fs::create_dir_all(dir)?;
    if slots.len() != manifest.slots.len() {
        return Err(Error::Profile("backup images do not match the manifest".to_string()));
    }
    for entry in &manifest.slots {
        let data = slots
            .iter()
            .find(|(slot, _)| *slot == entry.slot)
            .ok_or_else(|| Error::Profile("missing backup image".to_string()))?;
        verify_image(&data.1, entry)?;
        if sha256_hex(&data.1) != entry.sha256 {
            return Err(Error::Profile("backup image SHA-256 does not match".to_string()));
        }
    }
    for (slot, data) in slots {
        let name = slot_file_name(*slot);
        let path = safe_path(dir, &name)?;
        crate::fs_utils::secure_write(&path, data)?;
    }
    let path = manifest_path(dir);
    let text = manifest.to_json()?;
    crate::fs_utils::secure_write(dir.join(MANIFEST_HASH_NAME), sha256_hex(text.as_bytes()))?;
    crate::fs_utils::secure_write(&path, text)?;
    Ok(())
}

/// Read and fully verify a backup directory.
///
/// # Errors
///
/// [`Error::Profile`] on any manifest, name, size, schema, CRC or SHA-256 mismatch; the file-system
/// errors of a missing or unreadable file propagate.
pub fn load_backup(dir: &Path) -> Result<LoadedBackup> {
    let text = std::fs::read_to_string(manifest_path(dir))
        .map_err(|e| Error::FileSystemError(format!("backup manifest {}: {e}", manifest_path(dir).display())))?;
    let expected = std::fs::read_to_string(dir.join(MANIFEST_HASH_NAME))?;
    if sha256_hex(text.as_bytes()) != expected.trim() {
        return Err(Error::Profile(
            "manifest SHA-256 does not match; refusing backup".to_string(),
        ));
    }
    let manifest = BackupManifest::from_json(&text)?;
    if !(1..=40).contains(&manifest.pulls_per_slot)
        || manifest.bytes_per_slot
            != manifest.pulls_per_slot * super::protocol::macho::profile::DEVICE_RESOURCE_BUFFER_LEN
    {
        return Err(Error::Profile(
            "backup manifest bytes_per_slot does not match pulls_per_slot".to_string(),
        ));
    }
    if manifest.slots.is_empty() {
        return Err(Error::Profile("backup manifest lists no slot".to_string()));
    }
    let mut seen = Vec::new();
    let mut slots = Vec::with_capacity(manifest.slots.len());
    for entry in &manifest.slots {
        if entry.config != entry.slot.saturating_add(1)
            || entry.bytes != manifest.bytes_per_slot
            || entry.file != slot_file_name(entry.slot)
        {
            return Err(Error::Profile("inconsistent backup slot metadata".to_string()));
        }
        if entry.slot > MAX_PROFILE_INDEX {
            return Err(Error::Profile(format!(
                "backup manifest names slot {}, above the highest slot {MAX_PROFILE_INDEX}",
                entry.slot
            )));
        }
        if seen.contains(&entry.slot) {
            return Err(Error::Profile(format!(
                "backup manifest names slot {} twice",
                entry.slot
            )));
        }
        seen.push(entry.slot);
        let path = safe_path(dir, &entry.file)?;
        if !std::fs::symlink_metadata(&path)?.file_type().is_file() {
            return Err(Error::Profile(
                "backup image must be a regular file, not a link".to_string(),
            ));
        }
        let data = std::fs::read(&path)
            .map_err(|e| Error::FileSystemError(format!("backup slot {} ({}): {e}", entry.slot, path.display())))?;
        if sha256_hex(&data) != entry.sha256 {
            return Err(Error::Profile(format!(
                "backup slot {} ({}) SHA-256 does not match the manifest: the file was changed",
                entry.slot, entry.file
            )));
        }
        verify_image(&data, entry)?;
        slots.push((entry.slot, data));
    }
    Ok(LoadedBackup { manifest, slots })
}

/// Join `name` to `dir`, refusing anything that is not a plain file name.
///
/// # Errors
///
/// [`Error::Profile`] when `name` is empty, absolute, or carries a path separator or `..`.
pub fn safe_path(dir: &Path, name: &str) -> Result<PathBuf> {
    if name.is_empty()
        || name.contains('/')
        || name.contains('\\')
        || name.contains(':')
        || name == "."
        || name == ".."
        || Path::new(name).is_absolute()
    {
        return Err(Error::Profile(format!(
            "backup file name {name:?} is not a plain file name"
        )));
    }
    Ok(dir.join(name))
}

/// Require a byte-exact full-region backup. Never synthesize a missing tail with zero padding.
///
/// # Errors
///
/// [`Error::Profile`] when the image is larger than the profile region or is not whole pulls.
pub fn restore_region(data: &[u8]) -> Result<Vec<u8>> {
    if data.is_empty()
        || !data
            .len()
            .is_multiple_of(super::protocol::macho::profile::DEVICE_RESOURCE_BUFFER_LEN)
    {
        return Err(Error::Profile(
            "restore image is not a whole number of pulls".to_string(),
        ));
    }
    if data.len() != PROFILE_REGION_BYTES {
        return Err(Error::Profile(format!(
            "restore image is {} bytes, the profile region holds {PROFILE_REGION_BYTES}",
            data.len()
        )));
    }
    Ok(data.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::keyboards::protocol::macho::profile::{APEX_PRO_2024_READ_BYTES, DEVICE_RESOURCE_BUFFER_LEN};

    fn image(schema: u16, len: usize) -> Vec<u8> {
        let mut data = vec![0u8; len];
        data[0..2].copy_from_slice(&schema.to_le_bytes());
        // Give the payload some non-zero body so a zero-filled image is distinguishable.
        for (i, byte) in data.iter_mut().enumerate().skip(2).take(64) {
            *byte = (i % 251) as u8;
        }
        data
    }

    fn schema_f_image() -> Vec<u8> {
        let mut data = vec![0u8; APEX_PRO_2024_READ_BYTES];
        data[0..2].copy_from_slice(&0x000Fu16.to_le_bytes());
        for (i, byte) in data.iter_mut().enumerate().skip(2).take(1024) {
            *byte = (i % 253) as u8;
        }
        let crc = compute_checksum(&data[..APEX_PRO_2024_CHECKSUM_OFFSET]);
        data[APEX_PRO_2024_CHECKSUM_OFFSET..APEX_PRO_2024_CHECKSUM_OFFSET + 4].copy_from_slice(&crc.to_le_bytes());
        data
    }

    #[test]
    fn sha_and_naming_are_stable() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(slot_file_name(0), "slot0.bin");
        assert_eq!(slot_file_name(4), "slot4.bin");
    }

    #[test]
    fn recovery_policy_requires_distinct_active_and_boot_facts_and_canary() {
        assert!(ensure_recovery_target(1, None, Some(0), true).is_err());
        assert!(ensure_recovery_target(1, Some(0), None, true).is_err());
        assert!(ensure_recovery_target(1, Some(1), Some(0), true).is_err());
        assert!(ensure_recovery_target(1, Some(0), Some(1), true).is_err());
        assert!(ensure_recovery_target(1, Some(0), Some(2), false).is_err());
        assert!(ensure_recovery_target(5, Some(0), Some(2), true).is_err());
        assert!(ensure_recovery_target(1, Some(5), Some(2), true).is_err());
        assert!(ensure_recovery_target(1, Some(0), Some(5), true).is_err());
        assert!(ensure_recovery_target(1, Some(0), Some(2), true).is_ok());
        assert!(ensure_deploy_allowed(0x1640).is_err());
        assert!(ensure_deploy_allowed(0x1612).is_ok());
    }

    #[test]
    fn a_manifest_round_trips_and_survives_a_backup_directory() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("backup");
        let slots = vec![(0u8, image(0x000B, 12_288)), (1u8, image(0x000B, 12_288))];
        let manifest = manifest_of(0x1640, "Apex Pro", Some("4.16.8"), 12, &slots).expect("a manifest");
        write_backup(&dir, &manifest, &slots).expect("a backup");
        let loaded = load_backup(&dir).expect("a verified backup");
        assert_eq!(loaded.manifest.product_id, 0x1640);
        assert_eq!(loaded.manifest.slots.len(), 2);
        assert_eq!(loaded.slot(1), Some(slots[1].1.as_slice()));
    }

    #[test]
    fn a_changed_file_is_refused() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("backup");
        let slots = vec![(0u8, image(0x000B, 12_288))];
        let manifest = manifest_of(0x1640, "Apex Pro", None, 12, &slots).expect("a manifest");
        write_backup(&dir, &manifest, &slots).expect("a backup");
        let path = dir.join(slot_file_name(0));
        let mut changed = std::fs::read(&path).expect("the image");
        changed[100] ^= 0xFF;
        std::fs::write(&path, changed).expect("the changed image");
        let error = load_backup(&dir).expect_err("a changed image is refused");
        assert!(error.to_string().contains("SHA-256"), "{error}");
    }

    #[test]
    fn a_manifest_of_another_format_is_refused() {
        let slots = vec![(0, image(0x000B, 12_288))];
        let mut manifest = manifest_of(0x1640, "Apex Pro", None, 12, &slots).expect("manifest");
        manifest.format = "something-else".to_string();
        let error =
            BackupManifest::from_json(&manifest.to_json().expect("JSON")).expect_err("a foreign manifest is refused");
        assert!(error.to_string().contains("format"), "{error}");
    }

    #[test]
    fn a_name_with_a_separator_is_refused() {
        let dir = Path::new("backup");
        for name in ["../escape.bin", "a/b.bin", "a\\b.bin", "", "."] {
            assert!(safe_path(dir, name).is_err(), "{name:?} must be refused");
        }
        assert!(safe_path(dir, "slot0.bin").is_ok());
    }

    #[test]
    fn a_schema_f_image_is_classified_by_its_crc() {
        let data = schema_f_image();
        let entry = classify(&data).expect("a valid schema F image");
        assert!(entry.schema_f);
        assert_eq!(entry.crc_ok, Some(true));
        let mut broken = data.clone();
        broken[100] ^= 0xFF;
        assert!(classify(&broken).is_err(), "a broken schema F CRC is refused");
    }

    #[test]
    fn a_schema_f_image_without_its_checksum_word_is_refused() {
        let short = image(0x000F, 12 * DEVICE_RESOURCE_BUFFER_LEN);
        assert!(classify(&short).is_err(), "12 pulls stop before the checksum");
    }

    #[test]
    fn restore_requires_the_entire_region_and_never_invents_padding() {
        assert!(restore_region(&image(0x000B, 12_288)).is_err());
        let region = restore_region(&image(0x000F, PROFILE_REGION_BYTES)).expect("a full region");
        assert_eq!(region.len(), PROFILE_REGION_BYTES);
        let oversized = vec![0u8; PROFILE_REGION_BYTES + DEVICE_RESOURCE_BUFFER_LEN];
        assert!(restore_region(&oversized).is_err());
    }

    #[test]
    fn full_five_slot_backup_preserves_every_byte_and_detects_manifest_corruption() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("backup");
        let mut full = schema_f_image();
        full.resize(PROFILE_REGION_BYTES, 0xA7);
        let slots: Vec<_> = (0..5).map(|slot| (slot, full.clone())).collect();
        let manifest = manifest_of(0x1640, "Apex Pro 2024", Some("4.16.8"), 40, &slots).expect("manifest");
        write_backup(&dir, &manifest, &slots).expect("backup");
        assert_eq!(load_backup(&dir).expect("verified").slots, slots);
        assert!(
            write_backup(&dir, &manifest, &slots).is_err(),
            "never overwrite an existing backup"
        );
        let path = manifest_path(&dir);
        let text = std::fs::read_to_string(&path).expect("manifest");
        std::fs::write(path, text.replace("Apex Pro 2024", "Other product")).expect("corrupt manifest");
        assert!(
            load_backup(&dir)
                .expect_err("corruption refused")
                .to_string()
                .contains("manifest SHA-256")
        );
    }

    #[test]
    fn recovery_plan_preserves_the_entire_raw_region() {
        use super::super::protocol::macho::profile::{OnboardWriteFrame, restore_write_plan};
        let mut full = schema_f_image();
        full.resize(PROFILE_REGION_BYTES, 0xA7);
        let plan = restore_write_plan(4, &full).expect("offline plan");
        assert_eq!(plan.push_count(), 40);
        let carried: Vec<u8> = plan
            .frames
            .iter()
            .filter_map(|frame| {
                if let OnboardWriteFrame::BufferWrite { data, .. } = frame {
                    Some(data.as_slice())
                } else {
                    None
                }
            })
            .flatten()
            .copied()
            .collect();
        assert_eq!(carried, full, "including nonzero tail bytes");
        assert!(matches!(
            plan.frames.last(),
            Some(OnboardWriteFrame::Commit { profile: 4 })
        ));
        full[100] ^= 1;
        assert!(restore_write_plan(4, &full).is_err());
    }

    #[test]
    fn invalid_geometry_duplicates_and_windows_stream_names_are_rejected() {
        let slots = vec![(0, image(0xB, 12_288))];
        for pulls in [0, 1, 41, usize::MAX] {
            assert!(manifest_of(0x1640, "Apex", None, pulls, &slots).is_err());
        }
        let duplicate = vec![slots[0].clone(), slots[0].clone()];
        assert!(manifest_of(0x1640, "Apex", None, 12, &duplicate).is_err());
        assert!(safe_path(Path::new("backup"), "slot0.bin:stream").is_err());
        const {
            assert!(
                !RESTORE_HARDWARE_QUALIFIED,
                "no hardware writer may be enabled by offline tests"
            )
        };
    }
}
