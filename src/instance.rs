//! One daemon at a time.
//!
//! The daemon owns the screens of the keyboards: it is the only component that
//! paints them, and it also owns the GameSense port. A second daemon would send
//! the same frames over the first and lose the port, so it steps aside and
//! leaves the devices to the one that holds the claim.
//!
//! The claim is a named mutex of the login session, not a file: Windows
//! releases it when the process ends, so a crash never leaves a daemon locked
//! out and nothing is written to disk.

#[cfg(windows)]
use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, SetLastError};
#[cfg(windows)]
use windows_sys::Win32::System::Threading::CreateMutexW;

/// The name of the claim. `Local\` scopes it to the login session: another user
/// logged in at the same time runs a daemon of their own.
#[cfg(windows)]
const NAME: &str = r"Local\OpenGG-daemon";

/// Holds the claim while the daemon runs.
#[derive(Debug)]
pub(crate) struct Claim {
    /// The mutex handle, or 0 when the system refused to make one.
    #[cfg(windows)]
    handle: isize,
}

impl Drop for Claim {
    fn drop(&mut self) {
        #[cfg(windows)]
        if self.handle != 0 {
            // SAFETY: the handle came from `CreateMutexW` and is closed once.
            unsafe { CloseHandle(self.handle as _) };
        }
    }
}

/// Take the claim, or `None` when another process already holds it.
///
/// A machine that refuses the mutex still gets a daemon: two daemons are a risk
/// of duplicate frames, not a reason to leave the keyboards unserved.
#[cfg(windows)]
pub(crate) fn claim() -> Option<Claim> {
    claim_named(NAME)
}

/// Take the claim under an explicit name.
#[cfg(windows)]
fn claim_named(name: &str) -> Option<Claim> {
    let name = wide(name);
    // SAFETY: the name is NUL-terminated, no security attributes are passed, the
    // mutex is not taken as owned, and the handle is closed or kept below.
    let handle = unsafe {
        // `CreateMutexW` only sets the last error when the name is taken, so it
        // is cleared first: a stale error must not pass for a running daemon.
        SetLastError(0);
        CreateMutexW(std::ptr::null(), 0, name.as_ptr())
    };
    if handle.is_null() {
        return Some(Claim { handle: 0 });
    }
    // SAFETY: read right after the call that sets it.
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        // SAFETY: the handle is not used after this point.
        unsafe { CloseHandle(handle) };
        return None;
    }
    Some(Claim {
        handle: handle as isize,
    })
}

/// Whether a daemon already holds the claim.
#[cfg(all(feature = "gui", windows))]
pub(crate) fn daemon_is_running() -> bool {
    let name = wide(NAME);
    // SAFETY: the same call as `claim`; the handle is closed before returning, so
    // this question never takes the claim away from the daemon.
    let handle = unsafe {
        SetLastError(0);
        CreateMutexW(std::ptr::null(), 0, name.as_ptr())
    };
    if handle.is_null() {
        return false;
    }
    let running = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    // SAFETY: the handle was created here and closing it only drops this
    // process' reference, not the claim of the daemon.
    unsafe { CloseHandle(handle) };
    running
}

#[cfg(not(windows))]
pub(crate) fn claim() -> Option<Claim> {
    // Other platforms have no named mutex here yet; the daemon runs as it did.
    Some(Claim {})
}

#[cfg(all(feature = "gui", not(windows)))]
pub(crate) fn daemon_is_running() -> bool {
    false
}

/// A NUL-terminated UTF-16 string for the wide API.
#[cfg(windows)]
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    /// A name no daemon uses, so the test never fights the real one.
    fn test_name() -> String {
        format!(r"Local\OpenGG-daemon-test-{}", std::process::id())
    }

    #[test]
    fn the_claim_is_exclusive_and_comes_back_when_released() {
        let name = test_name();
        let first = claim_named(&name).expect("the first claim is free");
        // `daemon_is_running` asks about the real name, so it is not used here:
        // the second claim on the same name is the question.
        assert!(claim_named(&name).is_none(), "the second claim waits");
        drop(first);
        let again = claim_named(&name).expect("the claim came back");
        drop(again);
    }
}
