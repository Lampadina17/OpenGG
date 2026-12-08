//! Cooperative, reentrant HID transaction lease for OpenGG.
//!
//! An OS file lock covers other handles/processes of the same user and VID/PID.
//! It cannot exclude GG or any application which does not participate in this protocol.
//! Model-wide locking is deliberately conservative when two identical boards are attached.

use std::fs::{File, OpenOptions};
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::thread::ThreadId;

use parking_lot::Mutex;

use crate::{Error, Result};

pub struct DeviceIoGate {
    path: PathBuf,
    owner: Mutex<LeaseState>,
}

#[derive(Default)]
struct LeaseState {
    thread: Option<ThreadId>,
    depth: usize,
    file: Option<File>,
}

impl DeviceIoGate {
    pub fn for_device(vendor_id: u16, product_id: u16) -> Self {
        let root = directories::BaseDirs::new()
            .map(|dirs| dirs.data_local_dir().to_path_buf())
            .unwrap_or_else(std::env::temp_dir);
        Self::at(
            root.join("OpenGG")
                .join("device-locks")
                .join(format!("hid-{vendor_id:04x}-{product_id:04x}.lock")),
        )
    }

    fn at(path: PathBuf) -> Self {
        Self {
            path,
            owner: Mutex::new(LeaseState::default()),
        }
    }

    /// Fail rather than waiting or interleaving another transfer. Reentrancy applies only
    /// to this gate on this thread, never to a second HID handle.
    pub fn acquire(&self) -> Result<DeviceIoGuard<'_>> {
        let thread = std::thread::current().id();
        let mut owner = self.owner.lock();
        if owner.thread == Some(thread) {
            owner.depth = owner
                .depth
                .checked_add(1)
                .ok_or_else(|| Error::Other("device lease depth overflow".to_string()))?;
            return Ok(DeviceIoGuard {
                gate: self,
                _same_thread: PhantomData,
            });
        }
        let parent = self
            .path
            .parent()
            .ok_or_else(|| Error::Other("invalid device lock path".to_string()))?;
        std::fs::create_dir_all(parent)?;
        let mut options = OpenOptions::new();
        options.read(true).write(true).create(true).truncate(false);
        let file = crate::fs_utils::secure_open(&self.path, &options)?;
        file.try_lock().map_err(|error| {
            Error::DeviceBusy(format!(
                "another OpenGG transaction holds the keyboard ({}): {error}",
                self.path.display()
            ))
        })?;
        owner.thread = Some(thread);
        owner.depth = 1;
        owner.file = Some(file);
        Ok(DeviceIoGuard {
            gate: self,
            _same_thread: PhantomData,
        })
    }

    pub fn lock_path(&self) -> &Path {
        &self.path
    }
}

/// The lease is intentionally !Send: a reentrant session must stay on its owning thread.
pub struct DeviceIoGuard<'a> {
    gate: &'a DeviceIoGate,
    _same_thread: PhantomData<Rc<()>>,
}

impl Drop for DeviceIoGuard<'_> {
    fn drop(&mut self) {
        let mut owner = self.gate.owner.lock();
        owner.depth -= 1;
        if owner.depth == 0 {
            owner.thread = None;
            // Closing the file releases the OS lock, including on process termination.
            drop(owner.file.take());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn separate_handles_and_threads_cannot_interleave_a_session() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("gate.lock");
        let gate = Arc::new(DeviceIoGate::at(path.clone()));
        let other = DeviceIoGate::at(path.clone());
        let session = gate.acquire().expect("session");
        let nested = gate.acquire().expect("same-thread reentrancy");
        assert!(other.acquire().is_err(), "separate handle must not enter");
        let concurrent = gate.clone();
        assert!(
            std::thread::spawn(move || concurrent.acquire().is_err())
                .join()
                .expect("thread")
        );
        drop(nested);
        assert!(other.acquire().is_err(), "nested call must not release outer session");
        drop(session);
        drop(other.acquire().expect("released session"));
    }

    #[test]
    fn nested_lease_survives_dropping_the_outer_guard_first() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("gate.lock");
        let first = DeviceIoGate::at(path.clone());
        let second = DeviceIoGate::at(path.clone());
        let outer = first.acquire().expect("outer");
        let nested = first.acquire().expect("nested");
        drop(outer);
        assert!(second.acquire().is_err());
        drop(nested);
        drop(second.acquire().expect("released"));
    }

    #[test]
    fn child_process_lock_probe() {
        if let Some(path) = std::env::var_os("OPENGG_TEST_GATE_PATH") {
            assert!(DeviceIoGate::at(PathBuf::from(path)).acquire().is_err());
        }
    }

    #[test]
    fn model_lease_excludes_another_process() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("gate.lock");
        let gate = DeviceIoGate::at(path.clone());
        let guard = gate.acquire().expect("parent session");
        let status = std::process::Command::new(std::env::current_exe().expect("test runner"))
            .args([
                "--exact",
                "devices::keyboards::io_gate::tests::child_process_lock_probe",
                "--nocapture",
            ])
            .env("OPENGG_TEST_GATE_PATH", &path)
            .status()
            .expect("child test process");
        assert!(status.success());
        drop(guard);
    }
}
