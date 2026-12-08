//! The on-board profile transfers of the legacy platform: the read, the write and the deploy.
//!
//! The Apex 7 (`0x1612`), the Apex Pro family (`0x1610`, `0x1614`, `0x1640`) and the Apex 7 TKL speak
//! this protocol: GG's "macho" file system, a 1,024-byte resource buffer the host pulls and reads back,
//! and a commit frame per window. The frames and the payload geometry live in
//! [`crate::devices::keyboards::protocol::macho::profile`]; this module is the transfer machinery.
//!
//! The machinery is the keyboard's, not the Apex 7's: every keyboard of the legacy platform runs it,
//! and the family decides how the payload is laid out (see
//! [`LegacyLayout`](crate::devices::keyboards::protocol::macho::profile::LegacyLayout)).
//!
//! Transfers run on the handle the device already owns - the collection the device manager opened, held
//! open for the whole transfer. `usbhid` polls a collection's interrupt endpoint only while a descriptor on
//! that node is open, so the interrupt reports the transfers consume (the `0x90` answer, the packet after
//! each pull) only arrive on a handle that stays open.
//!
//! Read, write and deploy of a profile slot are confirmed on hardware on an Apex 7 (`0x1612`) under Linux
//! (2026-10-20). The frames are the same for every keyboard of the platform.

use std::time::{Duration, Instant};

use crate::devices::device_name_from_product_id;
use crate::devices::hid_reports::{
    FirmwareSource, HidCommand, ONBOARD_FEATURE_REPORT_SIZE, ONBOARD_OUTPUT_REPORT_SIZE, OnboardBufferReadCommand,
    OnboardBufferWriteCommand, OnboardFileCommitCommand, OnboardFileOpenCommand, OnboardFirmwareVersionCommand,
    OnboardLayoutQueryCommand, OnboardPayloadPullCommand, OnboardPayloadPushCommand, OnboardProfileDeployCommand,
};
use crate::devices::keyboards::onboard::OnboardWriteFrame;
use crate::devices::keyboards::protocol::macho::profile::{
    ChunkRecord, DEVICE_RESOURCE_BUFFER_LEN, GG_GAP_MS, GG_INPUT_READ_BYTES, MAX_READ_LEN, OnboardWritePlan,
    PAYLOAD_READ_LEN, PULLS_PER_FILE, ProfileImage, READ_REPLY_FRAMING_LEN, READ_REPORT_LEN, READS_PER_PULL, ReadReply,
    WriteStats, hex_of, parse_firmware_version, parse_read_reply_at, profile_file_id, reply_mismatch, schema_of,
    validate_profile,
};
use crate::devices::keyboards::{GenericKeyboard, Keyboard};
use crate::error::{Error, Result};

/// A payload read reply arrives as `[report ID][641 bytes]`, and a header-echoing reply spends
/// [`READ_REPLY_FRAMING_LEN`] of those bytes on its header: that is why a read frame never asks for more
/// than [`MAX_READ_LEN`] (636) - a larger ask could not be carried by any reply.
const _: () = assert!(MAX_READ_LEN + READ_REPLY_FRAMING_LEN < READ_REPLY_BUFFER_LEN);

/// Report number to ask for when reading a payload read back: **0** - `GET_REPORT wValue 0x0300 wIndex 1`
/// in the reference capture. The kernel writes the device's own report-ID byte into byte 0, so the reply's
/// leading `03` arrives there whatever we ask for. Confirmed on hardware on an Apex 7 (`0x1612`).
const READ_REPLY_ID: u8 = 0x00;
/// Buffer size to hand the transport when reading a payload read back: [`READ_REPORT_LEN`] + 1 (643). The
/// buffer carries the report-number byte (0) in front of the data, and with report number 0 the kernel drops
/// that byte from the request, so the wire `wLength` is [`READ_REPORT_LEN`] (642), the value the capture shows.
/// It is the `wLength` that must not be 643: a 643-byte `GET_REPORT` never completes.
const READ_REPLY_BUFFER_LEN: usize = READ_REPORT_LEN + 1;
/// Poll acknowledges and status reports the reply collector skips.
const ACK_REPORT_IDS: [u8; 2] = [0x0B, 0x12];
/// Bytes to read for the pacing packet that follows a pull. The pull has no answer of its own: the device
/// keeps streaming its ordinary input reports (report `0x01`, all-zero on an idle keyboard, 1.7-3.7 ms after
/// the pull in the capture) and GG consumes one packet per chunk as pacing, taking no bytes from it.
const PULL_ACK_LEN: usize = GG_INPUT_READ_BYTES;
/// Polls per reply collection round, in milliseconds.
const REPLY_POLL_MS: u64 = 50;
/// Reply budget for one payload read, in milliseconds: the feature-report poll loop runs until this
/// expires, then the input-endpoint fallback starts. A fixed budget, not a caller-set deadline.
const REPLY_BUDGET_MS: u64 = 2_000;
/// Input-report polls allowed per reply before giving up.
const REPLY_INPUT_ATTEMPTS: u32 = 20;
/// Reads allowed per pull before giving up (the device streams input reports, so one answer is expected).
const PULL_ACK_ATTEMPTS: u32 = 4;
/// Bytes to read for the firmware poll's answer: GG's input read size, [`GG_INPUT_READ_BYTES`] (a
/// report-ID slot plus 64 data bytes), which the answer fits (`0x6E` with the ASCII version).
const FIRMWARE_REPLY_LEN: usize = GG_INPUT_READ_BYTES;
/// Reads allowed for the firmware poll's answer. One: the version is informational, so the read must not
/// spend time waiting on a keyboard that answers nothing.
const FIRMWARE_REPLY_ATTEMPTS: u32 = 1;
/// Reads allowed for the layout query's answer: a few, so a report still queued does not hide it.
const LAYOUT_REPLY_ATTEMPTS: u32 = 4;
/// Size of the schema probe pull, in bytes: the 2-byte probe on the profile file of slot 0 the reference
/// capture shows in front of the file read (`[85][00][0201][0][2]`, answered `03 0b 00`).
const PROBE_PULL_LEN: u16 = 2;
/// Largest input report a profile collection can return (Apex 7 profile collections report 1024).
const INPUT_REPORT_MAX_LEN: usize = 1024;
/// Wall-clock erase/open budget: GG configures 5,000 ms for this operation.
const WRITE_OPEN_ACK_BUDGET_MS: u64 = 5_000;
/// Wall-clock push budget. Unrelated input reports never consume a retry counter.
const WRITE_PUSH_ACK_BUDGET_MS: u64 = 1_000;
const COMMIT_BUDGET_MS: u64 = 5_000;
/// Status byte every write-side answer carries. Confirmed on hardware on an Apex 7 (`0x1612`): every
/// answer a write gets carries it. What it means beyond "accepted" is observed, not proven; a write stops
/// on any other value, because the frames after a refused one build on it.
const WRITE_ACK_STATUS_OK: u8 = 0x01;

impl GenericKeyboard {
    /// Default read: thirteen raw windows for Apex Pro 2024, twelve legacy windows for other boards.
    pub fn read_profile(&self, profile: u8) -> Result<ProfileImage> {
        if self.info.product_id == crate::devices::product_ids::APEX_PRO_2024 {
            return self.read_profile_region(
                profile,
                crate::devices::keyboards::protocol::macho::profile::APEX_PRO_2024_PULLS,
            );
        }
        self.read_profile_region_impl(profile, PULLS_PER_FILE, false)
    }

    /// Read `pulls` resource-buffer windows of one slot. The default read is [`Self::read_profile`];
    /// this entry point exists for a backup, which wants the whole region (40 windows) and the observed
    /// Apex Pro 2024 schema `0x000F`, whose checksum sits past the twelfth window.
    ///
    /// Read-only: the frames are the firmware poll (`0x90`), a pull (`0x85`) and a payload read (`0x83`),
    /// and no write opcode is built here.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidConfig`] when the slot or the pull count is out of range, and the transfer errors
    /// of a keyboard that does not answer.
    pub fn read_profile_region(&self, profile: u8, pulls: usize) -> Result<ProfileImage> {
        self.read_profile_region_impl(profile, pulls, true)
    }

    fn read_profile_region_impl(&self, profile: u8, pulls: usize, raw: bool) -> Result<ProfileImage> {
        validate_profile(profile)?;
        let max_pulls =
            crate::devices::keyboards::protocol::macho::profile::PROFILE_REGION_BYTES / DEVICE_RESOURCE_BUFFER_LEN;
        if pulls == 0 || pulls > max_pulls {
            return Err(Error::InvalidConfig(format!(
                "a profile read pulls 1..={max_pulls} windows, not {pulls}"
            )));
        }
        let _transaction = self.begin_onboard_transaction()?;
        let fs_id = profile_file_id(profile);
        let read_len = PAYLOAD_READ_LEN as u16;
        let image_len = pulls * DEVICE_RESOURCE_BUFFER_LEN;

        // The geometry this platform's read always has; `opengg --debug onboard read ...` shows it before
        // the first byte moves.
        tracing::info!(
            "onboard read geometry: profile slot {profile} = GG config {} (file {fs_id:04X}) is {pulls} pulls of \
             {DEVICE_RESOURCE_BUFFER_LEN} bytes, {} payload reads of {PAYLOAD_READ_LEN} bytes, {image_len} of the {} \
             region bytes covered",
            profile + 1,
            pulls * READS_PER_PULL,
            crate::devices::keyboards::protocol::macho::profile::PROFILE_REGION_BYTES,
        );

        // GG polls the firmware version in front of a profile session. The version is informational, so a
        // refused or unanswered poll is recorded and the read continues (see [`Self::firmware_version`]).
        let firmware = match self.firmware_version(FirmwareSource::Keyboard) {
            Ok(version) => version,
            Err(e) => {
                tracing::debug!("onboard read: firmware poll failed: {e}");
                None
            }
        };

        // GG's 2-byte probe follows, and the schema word it answers decides whether this read can decode
        // what it is about to pull (see [`Self::probe_schema`]).
        // Raw-region backup must preserve empty slots as well, without asking a legacy codec
        // to interpret their schema. The historical 12-window read retains its probe.
        if !raw {
            self.probe_schema(fs_id)?;
        }

        let mut chunks: Vec<ChunkRecord> = Vec::with_capacity(pulls);
        for chunk in 0..pulls {
            let file_offset = (chunk * DEVICE_RESOURCE_BUFFER_LEN) as u32;
            let (ack_report_id, ack_hex) = self.pull_window(fs_id, file_offset, DEVICE_RESOURCE_BUFFER_LEN as u16)?;
            let mut reads: Vec<ReadReply> = Vec::with_capacity(READS_PER_PULL);
            for read in 0..READS_PER_PULL {
                let buffer_offset = (read * PAYLOAD_READ_LEN) as u16;
                reads.push(self.read_window(&format!("chunk {chunk}"), buffer_offset, read_len)?);
            }
            chunks.push(ChunkRecord {
                index: chunk,
                fs_id,
                file_offset,
                ack_report_id,
                ack_hex,
                reads,
            });
        }

        let mut image = if raw {
            ProfileImage::assemble_raw_with_len(profile, chunks, image_len)?
        } else {
            ProfileImage::assemble_with_len(profile, chunks, image_len)?
        };
        image.firmware = firmware;
        // The bytes are stamped with the keyboard they came off: the layout, the encodable fields and
        // the feature set are all per device, so a profile file has to name its model.
        let info = &self.info;
        image.product_id = Some(info.product_id);
        image.product = Some(device_name_from_product_id(info.product_id).to_string());
        Ok(image)
    }

    pub fn write_profile(&self, profile: u8, payload: &[u8]) -> Result<WriteStats> {
        let codec = self
            .onboard_codec()
            .ok_or_else(|| Error::Profile("this keyboard has no on-board profile codec".to_string()))?;
        let plan = codec.write_plan(profile, payload)?;
        let _transaction = self.begin_onboard_transaction()?;
        for line in codec.write_banner_lines() {
            tracing::info!("onboard write geometry: {line}");
        }
        let stats = self.send_write_plan(&plan, codec.write_ack_report_ids())?;

        // Give time for the profile to settle before switching, this is the same as GG.
        std::thread::sleep(Duration::from_millis(
            crate::devices::keyboards::protocol::macho::profile::DEPLOY_SETTLE_MS,
        ));
        self.deploy_frame(profile)?;
        Ok(stats)
    }

    /// Restore one verified backup image into one slot **without deploying it**.
    ///
    /// The image must be a full [`PROFILE_REGION_BYTES`](crate::devices::keyboards::protocol::macho::profile::PROFILE_REGION_BYTES)
    /// region of the observed Apex Pro 2024 schema `0x000F` whose CRC matches; the frames come from
    /// [`restore_write_plan`](crate::devices::keyboards::protocol::macho::profile::restore_write_plan), which invents
    /// no byte. Nothing is deployed: the caller reads the slot back and compares before it decides to send
    /// the separate deploy frame.
    ///
    /// # Errors
    ///
    /// The plan's own refusals and the transfer errors of a keyboard that stops answering.
    pub fn restore_profile_region(&self, profile: u8, region: &[u8]) -> Result<WriteStats> {
        if self.info.product_id != crate::devices::product_ids::APEX_PRO_2024 {
            return Err(Error::Profile(
                "restore is restricted to Apex Pro 2024 (0x1640)".to_string(),
            ));
        }
        let plan = crate::devices::keyboards::protocol::macho::profile::restore_write_plan(profile, region)?;
        // Offline checks cannot qualify a writer after the previous unsafe hardware result.
        // Keep the normal writer AND this recovery writer fail-closed until a canary is reviewed.
        if !crate::devices::keyboards::backup::RESTORE_HARDWARE_QUALIFIED {
            return Err(Error::Profile(
                "restore hardware writes are not qualified; no frames sent".to_string(),
            ));
        }
        // Active/boot selection and a canary are not derivable from a profile CRC.
        // This independent gate prevents enabling erases by changing a single boolean.
        crate::devices::keyboards::backup::ensure_recovery_target(profile, None, None, false)?;
        let _transaction = self.begin_onboard_transaction()?;
        tracing::info!(
            "onboard restore: slot {profile} (file {:04X}), {} region bytes, {} frames, checksum {:08X}; \
             no deploy frame is sent",
            plan.fs_id,
            plan.region_bytes,
            plan.frames.len(),
            plan.checksum
        );
        self.send_write_plan(&plan, [0x88, 0x05])
    }

    /// [EXPERIMENTAL] Send a checked canary (see [`crate::devices::keyboards::apex_pro::gen3::editor`]) into its slot, **without deploying
    /// it**.
    ///
    /// This is the one writer that bypasses [`RESTORE_HARDWARE_QUALIFIED`](crate::devices::keyboards::backup::RESTORE_HARDWARE_QUALIFIED):
    /// it is the path that qualifies the writer. What it accepts is narrower than the restore: a
    /// [`CanaryPlan`](crate::devices::keyboards::apex_pro::gen3::editor::CanaryPlan) exists only after two identical complete reads of a
    /// non-active slot, a diff limited to one normal key code and the CRC, and frames that build. The frames
    /// are the restore's, matched byte for byte against GG's capture; the write stops at the first answer that
    /// is not `88 01` / `05 01`.
    ///
    /// # Errors
    ///
    /// Another keyboard, the plan's own refusals, and the transfer errors of a keyboard that stops answering
    /// or refuses a frame. After an error the slot's state is unknown: read it back.
    pub fn canary_write_region(
        &self,
        plan: &crate::devices::keyboards::apex_pro::gen3::editor::CanaryPlan,
    ) -> Result<WriteStats> {
        if self.info.product_id != crate::devices::product_ids::APEX_PRO_2024 {
            return Err(Error::Profile(
                "the canary is restricted to Apex Pro 2024 (0x1640)".to_string(),
            ));
        }
        let write = plan.write_plan()?;
        let _transaction = self.begin_onboard_transaction()?;
        tracing::info!(
            "onboard canary: slot {} (file {:04X}), {} region bytes, {} frames, {} changed bytes, checksum \
             {:08X}; no deploy frame is sent",
            plan.slot(),
            write.fs_id,
            write.region_bytes,
            write.frames.len(),
            plan.changed_offsets().len(),
            write.checksum
        );
        self.send_write_plan(&write, [0x88, 0x05])
    }

    /// [EXPERIMENTAL] Deploy a slot a [`DeployProof`](crate::devices::keyboards::apex_pro::gen3::editor::DeployProof) allows: the verified
    /// canary slot, or the slot that was running, while each still holds the bytes its journal recorded.
    ///
    /// # Errors
    ///
    /// Another keyboard and transfer errors.
    pub fn canary_deploy(&self, proof: &crate::devices::keyboards::apex_pro::gen3::editor::DeployProof) -> Result<()> {
        if self.info.product_id != crate::devices::product_ids::APEX_PRO_2024 {
            return Err(Error::Profile(
                "the canary is restricted to Apex Pro 2024 (0x1640)".to_string(),
            ));
        }
        let profile = proof.slot();
        validate_profile(profile)?;
        let _transaction = self.begin_onboard_transaction()?;
        self.write_output_command(OnboardProfileDeployCommand { profile })
            .map_err(|e| self.frame_error("deploy", &format!("slot {profile}"), e))?;
        std::thread::sleep(Duration::from_millis(
            crate::devices::keyboards::protocol::macho::profile::DEPLOY_SETTLE_MS,
        ));
        Ok(())
    }

    fn send_write_plan(&self, plan: &OnboardWritePlan, ack_ids: [u8; 2]) -> Result<WriteStats> {
        tracing::info!(
            "onboard write: slot {} (file {:04X}) of {} payload bytes padded to {}, {} frames, {} ms \
             between them, on {}",
            plan.profile,
            plan.fs_id,
            plan.payload_len,
            plan.region_bytes,
            plan.frames.len(),
            GG_GAP_MS,
            self.collection_label()
        );

        let mut stats = WriteStats::default();
        for frame in &plan.frames {
            match frame {
                OnboardWriteFrame::FileOpen { fs_id } => {
                    self.write_output_command(OnboardFileOpenCommand { fs_id: *fs_id })
                        .map_err(|e| self.frame_error("file open", &format!("file {fs_id:04X}"), e))?;
                    stats.frames_sent += 1;
                    stats.acks += self.await_write_ack(ack_ids[0], WRITE_OPEN_ACK_BUDGET_MS, "file open")?;
                }
                OnboardWriteFrame::BufferWrite { buffer_offset, data } => {
                    self.write_feature_command(OnboardBufferWriteCommand {
                        buffer_offset: *buffer_offset,
                        data,
                    })
                    .map_err(|e| {
                        self.frame_error(
                            "buffer write",
                            &format!("buffer offset {buffer_offset} size {}", data.len()),
                            e,
                        )
                    })?;
                    stats.frames_sent += 1;
                    stats.bytes_written += data.len();
                }
                OnboardWriteFrame::Push {
                    fs_id,
                    file_offset,
                    size,
                } => {
                    self.write_output_command(OnboardPayloadPushCommand {
                        fs_id: *fs_id,
                        file_offset: *file_offset,
                        size: *size,
                    })
                    .map_err(|e| {
                        self.frame_error("push", &format!("file {fs_id:04X} offset {file_offset} size {size}"), e)
                    })?;
                    stats.frames_sent += 1;
                    stats.pushes += 1;
                    stats.acks += self.await_write_ack(ack_ids[1], WRITE_PUSH_ACK_BUDGET_MS, "push")?;
                }
                OnboardWriteFrame::Commit { profile } => {
                    // GG reads an input report after EB. This is pacing, not validation:
                    // only complete read-back can verify the resulting stored bytes.
                    self.write_output_command(OnboardFileCommitCommand { profile: *profile })
                        .map_err(|e| self.frame_error("commit", &format!("slot {profile}"), e))?;
                    stats.frames_sent += 1;
                    commit_barrier(
                        || {
                            self.read_protocol_report(PULL_ACK_LEN, Duration::from_millis(COMMIT_BUDGET_MS), |r| {
                                !r.is_empty()
                            })
                        },
                        std::thread::sleep,
                    )?;
                }
            }
            if GG_GAP_MS > 0 {
                std::thread::sleep(Duration::from_millis(GG_GAP_MS));
            }
        }
        Ok(stats)
    }

    pub fn deploy_profile(&self, profile: u8) -> Result<()> {
        crate::devices::keyboards::backup::ensure_deploy_allowed(self.info.product_id)?;
        validate_profile(profile)?;
        let _transaction = self.begin_onboard_transaction()?;
        self.deploy_frame(profile)
    }

    fn deploy_frame(&self, profile: u8) -> Result<()> {
        crate::devices::keyboards::backup::ensure_deploy_allowed(self.info.product_id)?;
        self.write_output_command(OnboardProfileDeployCommand { profile })
            .map_err(|e| self.frame_error("deploy", &format!("slot {profile}"), e))?;
        std::thread::sleep(Duration::from_millis(
            crate::devices::keyboards::protocol::macho::profile::DEPLOY_SETTLE_MS,
        ));
        Ok(())
    }

    fn frame_error(&self, kind: &str, what: &str, e: Error) -> Error {
        Error::DeviceCommunication(format!(
            "onboard write frame {kind} ({what}) on {} rejected: {e}",
            self.collection_label()
        ))
    }

    fn await_write_ack(&self, expected_id: u8, budget_ms: u64, label: &str) -> Result<usize> {
        let path = self.collection_label();
        let answer = self
            .read_protocol_report(PULL_ACK_LEN, Duration::from_millis(budget_ms), |report| {
                report.first() == Some(&expected_id)
            })?
            .ok_or_else(|| {
                Error::DeviceCommunication(format!(
                    "onboard write on {path}: {label} answered nothing within {budget_ms} ms; stored state \
                     may be incomplete, so the write stops here"
                ))
            })?;
        let status = answer.get(1).copied().unwrap_or(0);
        if status != WRITE_ACK_STATUS_OK {
            return Err(Error::DeviceCommunication(format!(
                "onboard write on {path}: {label} answered status {status:#04x}; the capture only \
                 ever shows {WRITE_ACK_STATUS_OK:#04x}, so the write stops here"
            )));
        }
        Ok(1)
    }

    /// Reads the schema word the keyboard answers with and checks it against the family's schemas.
    ///
    /// The schema word names the revision of the settings the payload holds: the Apex 7 answers
    /// `0x000A` or `0x000B`, the Apex Pro family one of `0x000A` .. `0x000F`.
    fn probe_schema(&self, fs_id: u16) -> Result<u16> {
        let codec = self
            .onboard_codec()
            .ok_or_else(|| Error::Profile("this keyboard has no on-board profile codec".to_string()))?;
        self.pull_window(fs_id, 0, PROBE_PULL_LEN)?;
        let reply = self.read_window("schema probe", 0, PAYLOAD_READ_LEN as u16)?;
        let schema = schema_of(&reply.data);
        if !codec.knows_schema(schema) {
            return Err(Error::Profile(format!(
                "device answers schema {schema:#06x} at payload offset 0; the {} family reads its own \
                 schemas only",
                codec.family_name()
            )));
        }
        Ok(schema)
    }

    fn pull_window(&self, fs_id: u16, file_offset: u32, size: u16) -> Result<(u8, String)> {
        let path = self.collection_label();
        self.write_output_command(OnboardPayloadPullCommand {
            fs_id,
            file_offset,
            size,
        })
        .map_err(|e| {
            Error::DeviceCommunication(format!(
                "onboard pull frame (file {fs_id:04X} offset {file_offset} size {size}) on {path} rejected: {e}"
            ))
        })?;
        match self.read_pull_ack()? {
            Some(report) if !report.is_empty() => Ok((report[0], hex_of(&report))),
            _ => Err(Error::DeviceCommunication(format!(
                "no pacing report after pull for file {fs_id:04X} offset {file_offset} on {path}; read stopped"
            ))),
        }
    }

    fn read_window(&self, label: &str, buffer_offset: u16, read_len: u16) -> Result<ReadReply> {
        let path = self.collection_label();
        self.write_feature_command(OnboardBufferReadCommand {
            buffer_offset,
            size: read_len,
        })
        .map_err(|e| {
            Error::DeviceCommunication(format!(
                "onboard read request for {label} buffer offset {buffer_offset} on {path} rejected: {e}"
            ))
        })?;
        // If there's no wait there's a race of whether the device prepares the buffer in time, resulting
        // in garbage reads
        std::thread::sleep(Duration::from_millis(1));
        let reply = self.read_reply_report(PAYLOAD_READ_LEN)?;
        let parsed = parse_read_reply_at(&reply, read_len, READ_REPLY_FRAMING_LEN)?;
        if let Some(msg) = reply_mismatch(&parsed, buffer_offset, read_len) {
            tracing::debug!("onboard read: {msg}");
        }
        if GG_GAP_MS > 0 {
            std::thread::sleep(Duration::from_millis(GG_GAP_MS));
        }
        Ok(parsed)
    }

    pub fn firmware_version(&self, source: FirmwareSource) -> Result<Option<String>> {
        let _transaction = self.begin_onboard_transaction()?;
        let path = self.collection_label();
        let frame = OnboardFirmwareVersionCommand { source };
        self.write_output_command(frame).map_err(|e| {
            Error::DeviceCommunication(format!(
                "onboard firmware poll {} on {path} rejected: {e}",
                frame.description()
            ))
        })?;
        // The answer lands 1-3 ms after the frame; GG's own cadence is one frame per GG_GAP_MS.
        if GG_GAP_MS > 0 {
            std::thread::sleep(Duration::from_millis(GG_GAP_MS));
        }
        let answer = self.read_protocol_report(
            FIRMWARE_REPLY_LEN,
            Duration::from_millis(u64::from(FIRMWARE_REPLY_ATTEMPTS) * REPLY_POLL_MS),
            |report| !report.is_empty(),
        )?;
        if answer.is_none() {
            tracing::debug!("onboard firmware poll on {path} answered nothing");
        }
        Ok(answer.as_deref().and_then(parse_firmware_version))
    }

    /// The layout and region the keyboard holds (`f4`, read-only), inside the caller's transaction. `None` when
    /// nothing that reads as an answer came back.
    pub fn board_layout(&self) -> Result<Option<crate::devices::keyboards::apex_pro::gen3::editor::BoardLayout>> {
        use crate::devices::keyboards::apex_pro::gen3::editor::BoardLayout;
        let path = self.collection_label();
        self.write_output_command(OnboardLayoutQueryCommand)
            .map_err(|e| Error::DeviceCommunication(format!("onboard layout query on {path} rejected: {e}")))?;
        // Every report that arrives is kept for the log: the shape of the answer on this transport is not yet
        // confirmed (GG's capture shows `01 03 00 ...` on the wire).
        let seen = std::cell::RefCell::new(Vec::new());
        let answer = self.read_protocol_report(
            FIRMWARE_REPLY_LEN,
            Duration::from_millis(u64::from(LAYOUT_REPLY_ATTEMPTS) * REPLY_POLL_MS),
            |report| {
                seen.borrow_mut().push(hex_of(&report[..report.len().min(8)]));
                BoardLayout::from_reply(report).is_some()
            },
        )?;
        if answer.is_none() {
            let seen = seen.into_inner();
            tracing::info!(
                "onboard layout query on {path}: no answer read as a layout; reports seen: {}",
                if seen.is_empty() {
                    "none".to_string()
                } else {
                    seen.join(" | ")
                }
            );
        }
        Ok(answer.as_deref().and_then(BoardLayout::from_reply))
    }

    fn read_reply_report(&self, payload_len: usize) -> Result<Vec<u8>> {
        let path = self.collection_label();
        let stop = Instant::now() + Duration::from_millis(REPLY_BUDGET_MS);
        let mut empty_answers = 0u32;
        let mut last_error: Option<Error> = None;

        while Instant::now() < stop {
            match self.read_profile_feature_packet(READ_REPLY_ID, READ_REPLY_BUFFER_LEN) {
                Ok(report) if reply_carries_payload(&report, payload_len) => return Ok(report),
                Ok(report) => {
                    empty_answers = empty_answers.saturating_add(1);
                    tracing::debug!(
                        "onboard read on {path}: feature reply of {} bytes (report {:#04X}) carries no \
                         payload of {payload_len} bytes",
                        report.len(),
                        report.first().copied().unwrap_or(0),
                    );
                }
                Err(e) => {
                    last_error = Some(Error::DeviceCommunication(format!("payload read on {path}: {e}")));
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(REPLY_POLL_MS));
        }

        let mut input_attempts = 0u32;
        while input_attempts < REPLY_INPUT_ATTEMPTS {
            input_attempts = input_attempts.saturating_add(1);
            match poll_outcome(
                self.read_profile_input_packet(INPUT_REPORT_MAX_LEN, REPLY_POLL_MS),
                &|report: &[u8]| reply_carries_payload(report, payload_len),
            ) {
                PollOutcome::Match(report) => {
                    tracing::debug!(
                        "onboard read: reply arrived on {path} as a {}-byte input report",
                        report.len()
                    );
                    return Ok(report);
                }
                PollOutcome::Skip(report) if !is_ack(&report) => {
                    tracing::debug!(
                        "onboard read on {path}: ignored a {}-byte input report (report {:#04X})",
                        report.len(),
                        report.first().copied().unwrap_or(0),
                    );
                }
                // A window that carried nothing is one of the attempts, not a failure of them.
                PollOutcome::Skip(_) | PollOutcome::Silence => {}
                PollOutcome::Failure(e) => {
                    tracing::debug!("onboard read on {path}: input report read failed: {e}");
                    break;
                }
            }
        }

        let reason = match last_error {
            Some(e) => e.to_string(),
            None => format!("{empty_answers} feature reply answer(s) carried no payload of {payload_len} bytes"),
        };
        Err(Error::DeviceCommunication(format!(
            "no profile payload reply from {path}: {reason}"
        )))
    }

    fn read_pull_ack(&self) -> Result<Option<Vec<u8>>> {
        self.read_protocol_report(
            PULL_ACK_LEN,
            Duration::from_millis(u64::from(PULL_ACK_ATTEMPTS) * REPLY_POLL_MS),
            |report| !report.is_empty(),
        )
    }

    fn collection_label(&self) -> String {
        let info = &self.info;
        format!(
            "vid {:04x}:pid {:04x} interface {} ({})",
            info.vendor_id, info.product_id, info.interface_number, info.path
        )
    }

    fn read_protocol_report(
        &self,
        len: usize,
        budget: Duration,
        want: impl Fn(&[u8]) -> bool,
    ) -> Result<Option<Vec<u8>>> {
        let start = Instant::now();
        collect_report_until(
            budget,
            || start.elapsed(),
            |timeout| self.read_profile_input_packet(len, timeout),
            want,
        )
    }

    fn write_output_command<C: HidCommand>(&self, command: C) -> Result<()> {
        let mut buffer = [0u8; ONBOARD_OUTPUT_REPORT_SIZE];
        let len = self.report_builder.build_report(command, &mut buffer)?;
        if len != buffer.len() {
            return Err(Error::DeviceCommunication(format!(
                "onboard output report built {len} of {} bytes",
                buffer.len()
            )));
        }
        self.write_profile_packet(&buffer)
    }

    fn write_feature_command<C: HidCommand>(&self, command: C) -> Result<()> {
        let mut buffer = [0u8; ONBOARD_FEATURE_REPORT_SIZE];
        let len = self.report_builder.build_report(command, &mut buffer)?;
        if len != buffer.len() {
            return Err(Error::DeviceCommunication(format!(
                "onboard feature report built {len} of {} bytes",
                buffer.len()
            )));
        }
        self.send_feature(&buffer, ONBOARD_FEATURE_REPORT_SIZE)
    }
}
/// The post-commit input read is pacing, never proof of successful validation.
fn commit_barrier(read: impl FnOnce() -> Result<Option<Vec<u8>>>, settle: impl FnOnce(Duration)) -> Result<()> {
    if !read()?.is_some_and(|report| !report.is_empty()) {
        return Err(Error::DeviceCommunication(
            "commit pacing timed out; stored state is unknown, do not deploy".to_string(),
        ));
    }
    settle(Duration::from_millis(
        crate::devices::keyboards::protocol::macho::profile::DEPLOY_SETTLE_MS,
    ));
    Ok(())
}

/// Time, not unrelated traffic volume, bounds ACK waits. Injected clock/read make
/// deadline and transport failure behaviour testable without HID handles or sleeps.
fn collect_report_until(
    budget: Duration,
    elapsed: impl Fn() -> Duration,
    mut read: impl FnMut(u64) -> Result<Option<Vec<u8>>>,
    want: impl Fn(&[u8]) -> bool,
) -> Result<Option<Vec<u8>>> {
    loop {
        let spent = elapsed();
        if spent >= budget {
            return Ok(None);
        }
        let timeout = (budget - spent).as_millis().min(u128::from(REPLY_POLL_MS)).max(1) as u64;
        if let Some(report) = read(timeout)? {
            if want(&report) {
                return Ok(Some(report));
            }
        }
    }
}

/// What one poll of the interrupt endpoint produced.
pub(crate) enum PollOutcome {
    /// A report that carries what the caller is waiting for.
    Match(Vec<u8>),
    /// A report the caller did not want.
    Skip(Vec<u8>),
    /// Nothing arrived.
    Silence,
    /// The poll failed.
    Failure(Error),
}

pub(crate) fn poll_outcome(read: Result<Option<Vec<u8>>>, want: &dyn Fn(&[u8]) -> bool) -> PollOutcome {
    match read {
        Ok(Some(report)) if want(&report) => PollOutcome::Match(report),
        Ok(Some(report)) => PollOutcome::Skip(report),
        Ok(None) => PollOutcome::Silence,
        Err(e) => PollOutcome::Failure(e),
    }
}

pub(crate) fn reply_carries_payload(report: &[u8], payload_len: usize) -> bool {
    if report.is_empty() {
        return false;
    }
    !ACK_REPORT_IDS.contains(&report[0]) && report.len() > payload_len
}

pub(crate) fn is_ack(report: &[u8]) -> bool {
    report.first().is_some_and(|id| ACK_REPORT_IDS.contains(id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::devices::keyboards::protocol::macho::profile::{
        DEVICE_RESOURCE_BUFFER_LEN, MAX_PROFILE_INDEX, PAYLOAD_READ_LEN, PROFILE_FS_BASE, PULLS_PER_FILE,
        READS_PER_PULL, profile_file_id, validate_profile,
    };
    use crate::devices::keyboards::protocol::macho::transfer::reply_carries_payload;

    #[test]
    fn commit_requires_pacing_then_settle_without_assuming_a_validation_ack() {
        use std::cell::RefCell;
        let events = RefCell::new(Vec::new());
        commit_barrier(
            || {
                events.borrow_mut().push("read");
                Ok(Some(vec![1, 0]))
            },
            |duration| {
                assert_eq!(duration, Duration::from_millis(250));
                events.borrow_mut().push("settle");
            },
        )
        .expect("pacing");
        assert_eq!(*events.borrow(), vec!["read", "settle"]);
        for response in [None, Some(Vec::new())] {
            assert!(commit_barrier(|| Ok(response), |_| panic!("no settle after failed read")).is_err());
        }
        assert!(
            commit_barrier(
                || Err(Error::DeviceCommunication("read failed".to_string())),
                |_| panic!("no settle after transport failure"),
            )
            .is_err()
        );
    }

    #[test]
    fn ack_wait_does_not_expire_after_many_unrelated_reports() {
        use std::cell::Cell;
        let ticks = Cell::new(0u64);
        let answer = collect_report_until(
            Duration::from_millis(5000),
            || Duration::from_millis(ticks.get()),
            |_| {
                ticks.set(ticks.get() + 1);
                Ok(Some(if ticks.get() == 306 { vec![0x88, 1] } else { vec![1, 0] }))
            },
            |report| report.first() == Some(&0x88),
        )
        .expect("transport");
        assert_eq!(answer, Some(vec![0x88, 1]));
        assert_eq!(ticks.get(), 306);
        assert_eq!(WRITE_OPEN_ACK_BUDGET_MS, 5000);
    }

    #[test]
    fn ack_deadline_caps_polls_and_propagates_transport_errors() {
        use std::cell::Cell;
        let ticks = Cell::new(0u64);
        let answer = collect_report_until(
            Duration::from_millis(125),
            || Duration::from_millis(ticks.get()),
            |timeout| {
                assert!(timeout <= 50 && timeout <= 125 - ticks.get());
                ticks.set(ticks.get() + timeout);
                Ok(Some(vec![1, 0]))
            },
            |report| report.first() == Some(&0x88),
        )
        .expect("transport");
        assert_eq!(answer, None);
        assert_eq!(ticks.get(), 125);
        let result = collect_report_until(
            Duration::from_secs(5),
            || Duration::ZERO,
            |_| Err(Error::DeviceCommunication("injected transport failure".to_string())),
            |_| true,
        );
        assert!(
            result
                .expect_err("error must not become silence")
                .to_string()
                .contains("injected transport failure")
        );
    }

    #[test]
    fn reply_carries_payload_needs_room_behind_the_report_id() {
        assert!(reply_carries_payload(&[0x03, 0x01, 0x02], 2));
        assert!(!reply_carries_payload(&[0x03, 0x01], 2));
        assert!(!reply_carries_payload(&[0x0B, 0x0a, 0x00, 0x00], 2));
        assert!(!reply_carries_payload(&[0x12, 0x00], 2));
        assert!(!reply_carries_payload(&[], 2));
    }

    #[test]
    fn the_read_geometry_is_the_captured_one() {
        assert_eq!(profile_file_id(0), PROFILE_FS_BASE);
        assert_eq!(
            PULLS_PER_FILE * DEVICE_RESOURCE_BUFFER_LEN,
            12_288,
            "the fixed read covers the payload of the reference capture"
        );
        assert_eq!(
            READS_PER_PULL,
            DEVICE_RESOURCE_BUFFER_LEN / PAYLOAD_READ_LEN,
            "the fixed read drains the buffer in 512-byte windows"
        );
        assert!(validate_profile(MAX_PROFILE_INDEX).is_ok());
        assert!(validate_profile(MAX_PROFILE_INDEX + 1).is_err());
    }

    mod onboard {
        use super::super::*;
        use crate::devices::product_ids;
        use crate::devices::{DeviceInfo, DeviceType};

        fn device_without_handle(product_id: u16) -> GenericKeyboard {
            let info = DeviceInfo {
                name: std::borrow::Cow::Borrowed("Test Apex 7"),
                device_type: DeviceType::Keyboard,
                vendor_id: crate::STEELSERIES_VENDOR_ID,
                product_id,
                interface_number: 1,
                usage_page: 0xFFC0,
                usage: 0x01,
                serial_number: None,
                manufacturer: Some("SteelSeries".to_string()),
                path: "/test/device/path".to_string(),
            };
            GenericKeyboard::new_without_device(info)
        }

        /// I due codec della famiglia: quello dell'Apex 7 e quello dell'Apex Pro.
        #[test]
        fn every_legacy_family_answers_its_own_codec() {
            let apex_7 = device_without_handle(product_ids::APEX_7);
            assert!(GenericKeyboard::supports_onboard_profile(&apex_7));
            assert!(matches!(
                apex_7.onboard_codec().map(|codec| codec.family_name()),
                Some(name) if name == "Apex 7"
            ));

            let apex_pro = device_without_handle(product_ids::APEX_PRO_2024);
            assert!(GenericKeyboard::supports_onboard_profile(&apex_pro));
            assert!(matches!(
                apex_pro.onboard_codec().map(|codec| codec.family_name()),
                Some(name) if name == "Apex Pro"
            ));

            // Una tastiera che non parla il protocollo non risponde con un codec.
            let other = device_without_handle(product_ids::APEX_PRO_TKL_2023);
            assert!(!GenericKeyboard::supports_onboard_profile(&other));
        }

        #[test]
        fn a_device_without_a_handle_says_so() {
            let keyboard = device_without_handle(product_ids::APEX_7);
            // report number 0 and a 642-byte ask: the payload read-back shape of the reference capture,
            // which the read side sends to the device verbatim as wLength 642
            match keyboard.read_profile_feature_packet(
                0x00,
                crate::devices::keyboards::protocol::macho::profile::READ_REPORT_LEN,
            ) {
                Ok(_) => panic!("a device without a handle must not answer a profile packet"),
                Err(error) => assert!(
                    error.to_string().contains("Device not connected"),
                    "the error is the shared handle-less message: {error}"
                ),
            }
        }

        #[test]
        fn recovery_writer_refuses_before_any_hardware_access() {
            let region = vec![0; crate::devices::keyboards::protocol::macho::profile::PROFILE_REGION_BYTES];
            let other = device_without_handle(product_ids::APEX_7);
            assert!(
                other
                    .restore_profile_region(0, &region)
                    .expect_err("wrong model")
                    .to_string()
                    .contains("restricted")
            );
            let keyboard = device_without_handle(product_ids::APEX_PRO_2024);
            let mut valid = region;
            valid[..2].copy_from_slice(&0xFu16.to_le_bytes());
            let offset = crate::devices::keyboards::protocol::macho::profile::APEX_PRO_2024_CHECKSUM_OFFSET;
            let crc = crate::devices::keyboards::protocol::macho::profile::compute_checksum(&valid[..offset]);
            valid[offset..offset + 4].copy_from_slice(&crc.to_le_bytes());
            assert!(
                keyboard
                    .restore_profile_region(0, &valid)
                    .expect_err("unqualified writer")
                    .to_string()
                    .contains("not qualified")
            );
        }

        #[test]
        fn direct_keyboard_deploy_is_refused_without_a_hardware_handle() {
            let keyboard = device_without_handle(product_ids::APEX_PRO_2024);
            assert!(
                keyboard
                    .deploy_profile(0)
                    .expect_err("blocked")
                    .to_string()
                    .contains("deploy is disabled")
            );
            assert!(
                keyboard
                    .deploy_frame(4)
                    .expect_err("blocked internally too")
                    .to_string()
                    .contains("deploy is disabled")
            );
        }

        #[test]
        fn a_read_asks_for_the_slot_it_names() {
            // The device carries no slot state: the slot is an argument, and slot 0 is the file the
            // capture read.
            assert_eq!(
                crate::devices::keyboards::protocol::macho::profile::profile_file_id(0),
                crate::devices::keyboards::protocol::macho::profile::PROFILE_FS_BASE
            );
            assert_eq!(
                crate::devices::keyboards::protocol::macho::profile::profile_file_id(4),
                0x0205
            );
        }
    }

    /// The distinction every poll of the interrupt endpoint is sorted into: a window that carried nothing
    /// spends one of the loop's attempts, a read failure ends the transfer.
    #[test]
    fn a_poll_window_that_carried_nothing_spends_an_attempt_and_a_read_failure_ends_it() {
        let want = |report: &[u8]| report.first() == Some(&0x05);
        assert!(
            matches!(poll_outcome(Ok(None), &want), PollOutcome::Silence),
            "a timeout is the normal state of a poll, not a failure: the loop polls the endpoint again"
        );
        assert!(
            matches!(poll_outcome(Ok(Some(vec![0x05, 0x01])), &want), PollOutcome::Match(_)),
            "the report the transfer is looking for ends the poll with its answer"
        );
        assert!(
            matches!(poll_outcome(Ok(Some(vec![0x01])), &want), PollOutcome::Skip(_)),
            "a report that is not the wanted one is skipped and the poll goes on"
        );
        let failure = poll_outcome(
            Err(crate::error::Error::DeviceCommunication(
                "input report read: Broken pipe".into(),
            )),
            &want,
        );
        assert!(
            matches!(failure, PollOutcome::Failure(_)),
            "a read failure is not a state to wait out: the transfer stops on it"
        );
    }
}
