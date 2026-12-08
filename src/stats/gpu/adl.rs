//! AMD GPU temperature through ADL.
//!
//! `atiadlxx.dll` is the user-mode library the AMD display driver installs. Only
//! its read side is used: a PMLOG snapshot of the adapter (`ADL2_New_QueryPMLogData_Get`,
//! the call GG's sensor stack and LibreHardwareMonitor read too). No kernel
//! driver, administrator right, vendor service or external process is involved,
//! nothing is written to the GPU, and PMLOG logging is never started.
//!
//! The layout and the sensor ids below were measured against the driver
//! installed on this machine (2026-11-15) and match ADL's public PMLOG
//! definition:
//!
//! - the snapshot is `{ i32 size; { i32 supported; i32 value }[256] }`, 2052 bytes;
//! - `ADL_PMLOG_TEMPERATURE_EDGE` is sensor 8, `ADL_PMLOG_TEMPERATURE_GFX` is 28,
//!   `ADL_PMLOG_CLK_GFXCLK` is 1 and `ADL_PMLOG_CLK_MEMCLK` is 2.
//!
//! On the RX 6650 XT of this machine sensor 8 reported 47 °C while sensor 27
//! (the hotspot) reported 55 °C and sensor 2 reported 2178 MHz, which is the
//! memory clock of the card: the snapshot carries plain degrees Celsius, not
//! millidegrees. A value outside the window of a GPU core is never reported.

use std::ffi::{c_int, c_void};
use std::mem::size_of;
use std::sync::OnceLock;

use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

/// `ADL_OK`.
const ADL_OK: c_int = 0;
/// `ADL_PMLOG_MAX_SENSORS`: the snapshot holds one entry per sensor id.
const PMLOG_MAX_SENSORS: usize = 256;
/// `ADL_PMLOG_TEMPERATURE_EDGE`: the temperature of the GPU die.
const PMLOG_TEMPERATURE_EDGE: usize = 8;
/// `ADL_PMLOG_TEMPERATURE_GFX`: the core temperature on drivers without an edge
/// sensor; LibreHardwareMonitor falls back to it in the same way.
const PMLOG_TEMPERATURE_GFX: usize = 28;
/// Degrees above this are not a GPU core reading.
const MAX_TEMPERATURE_C: c_int = 150;
/// How far the aliases of one GPU may differ before the sample is ambiguous.
const ALIAS_TOLERANCE_C: f32 = 2.0;

/// One sensor of a PMLOG snapshot.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct SensorData {
    supported: c_int,
    value: c_int,
}

/// ADL's `ADLPMLogDataOutput`: a snapshot of every sensor of one adapter.
#[repr(C)]
#[derive(Clone, Copy)]
struct PMLogDataOutput {
    size: c_int,
    sensors: [SensorData; PMLOG_MAX_SENSORS],
}

impl PMLogDataOutput {
    fn zeroed() -> Self {
        // SAFETY: every field is a plain integer or an array of them, so the
        // all-zero bit pattern is a valid value of this type.
        let mut snapshot: Self = unsafe { std::mem::zeroed() };
        snapshot.size = size_of::<Self>() as c_int;
        snapshot
    }
}

/// The allocation callback ADL needs while it builds its control block.
///
/// The driver frees those buffers against the C runtime of the process, so the
/// memory is taken from that same runtime instead of the Rust allocator.
extern "system" fn allocate(size: c_int) -> *mut c_void {
    if size <= 0 {
        return std::ptr::null_mut();
    }
    // SAFETY: a positive size is passed through to the C allocator unchanged.
    unsafe { malloc(size as usize) }
}

unsafe extern "C" {
    fn malloc(size: usize) -> *mut c_void;
}

type MainControlCreate =
    unsafe extern "system" fn(extern "system" fn(c_int) -> *mut c_void, c_int, *mut isize) -> c_int;
type AdapterNumberGet = unsafe extern "system" fn(isize, *mut c_int) -> c_int;
type PMLogDataGet = unsafe extern "system" fn(isize, c_int, *mut PMLogDataOutput) -> c_int;

struct Adl {
    context: isize,
    query: PMLogDataGet,
    adapters: Vec<c_int>,
}

/// The temperature of the only AMD core on this machine, in degrees Celsius.
///
/// `amd_adapters` is how many AMD adapters the caller saw through DXGI. ADL
/// indexes the adapters the driver knows and carries no LUID, so the mapping
/// between the two lists cannot be proven: a single AMD adapter leaves nothing
/// to confuse, more than one reports no reading. Among ADL's own adapters the
/// one that answers with a plausible core temperature is taken, and only when
/// exactly one does.
pub(super) fn temperature_c(amd_adapters: usize) -> Option<f32> {
    if amd_adapters != 1 {
        return None;
    }
    static ADL: OnceLock<Option<Adl>> = OnceLock::new();
    ADL.get_or_init(Adl::open).as_ref()?.temperature()
}

impl Adl {
    /// Open the driver's ADL library and read its adapter list.
    fn open() -> Option<Self> {
        let module = load_module()?;
        // SAFETY: the module stays loaded for the life of the process, and every
        // export is checked to be present before it is called.
        unsafe {
            let create: MainControlCreate = symbol(module, b"ADL2_Main_Control_Create\0")?;
            let mut context: isize = 0;
            if create(allocate, 1, &mut context) != ADL_OK {
                return None;
            }
            let number: AdapterNumberGet = symbol(module, b"ADL2_Adapter_NumberOfAdapters_Get\0")?;
            let query: PMLogDataGet = symbol(module, b"ADL2_New_QueryPMLogData_Get\0")?;

            let mut count: c_int = 0;
            if number(context, &mut count) != ADL_OK || !(1..=64).contains(&count) {
                return None;
            }

            Some(Self {
                context,
                query,
                adapters: (0..count).collect(),
            })
        }
    }

    /// Read the temperature of the AMD adapters that answer, in degrees Celsius.
    fn temperature(&self) -> Option<f32> {
        let readings: Vec<f32> = self.adapters.iter().filter_map(|&index| self.snapshot(index)).collect();
        single_gpu_reading(&readings)
    }

    /// The core temperature of one adapter index, from one PMLOG snapshot.
    fn snapshot(&self, index: c_int) -> Option<f32> {
        let mut data = PMLogDataOutput::zeroed();
        // SAFETY: the context comes from the driver, the index comes from the
        // driver's own adapter count and the output points at a struct of the
        // size and shape the call expects.
        if unsafe { (self.query)(self.context, index, &mut data) } != ADL_OK {
            return None;
        }
        [PMLOG_TEMPERATURE_EDGE, PMLOG_TEMPERATURE_GFX]
            .into_iter()
            .filter_map(|sensor| {
                let entry = data.sensors[sensor];
                (entry.supported != 0).then_some(entry.value)
            })
            .find_map(celsius)
    }
}

/// Reduce the readings of ADL's adapters to the one temperature they agree on.
///
/// ADL lists a physical GPU once per display output: this machine shows six
/// aliases of the RX 6650 XT and every one reads the same sensor. Aliases that
/// agree within [`ALIAS_TOLERANCE_C`] are one reading; readings that differ mean
/// more than one GPU answered, and then nothing is reported.
fn single_gpu_reading(readings: &[f32]) -> Option<f32> {
    let first = *readings.first()?;
    readings
        .iter()
        .all(|celsius| (celsius - first).abs() <= ALIAS_TOLERANCE_C)
        .then_some(first)
}

/// Degrees to a reading, or `None` when the value cannot be a core temperature.
fn celsius(degrees: c_int) -> Option<f32> {
    if !(0..=MAX_TEMPERATURE_C).contains(&degrees) {
        return None;
    }
    Some(degrees as f32)
}

fn load_module() -> Option<isize> {
    let name: Vec<u16> = "atiadlxx.dll\0".encode_utf16().collect();
    // SAFETY: name is NUL-terminated; a null handle means the driver is absent.
    let module = unsafe { LoadLibraryW(name.as_ptr()) };
    (!module.is_null()).then_some(module as isize)
}

/// Resolve one export, or `None` when the installed driver does not have it.
///
/// # Safety
///
/// The caller must name an export whose signature is `T`.
unsafe fn symbol<T: Copy>(module: isize, name: &[u8]) -> Option<T> {
    // SAFETY: the module is loaded for the life of the process and name is NUL-terminated.
    let address = unsafe { GetProcAddress(module as _, name.as_ptr().cast()) }?;
    // SAFETY: every ADL export is a function pointer, so the value is pointer-sized
    // in both types; the caller guarantees the signature.
    Some(unsafe { std::mem::transmute_copy(&address) })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The same bytes LibreHardwareMonitor marshals for `ADLPMLogDataOutput`.
    #[test]
    fn pmlog_snapshot_has_the_size_the_driver_reports() {
        assert_eq!(size_of::<PMLogDataOutput>(), 2052);
        assert_eq!(size_of::<SensorData>(), 8);
    }

    #[test]
    fn a_temperature_outside_a_core_is_not_a_reading() {
        assert_eq!(celsius(47), Some(47.0));
        assert_eq!(celsius(0), Some(0.0));
        assert_eq!(celsius(-1), None);
        assert_eq!(celsius(MAX_TEMPERATURE_C + 1), None);
        // A driver that reported millidegrees would land here and stay unshown.
        assert_eq!(celsius(47_000), None);
    }

    #[test]
    fn aliases_of_one_gpu_are_one_reading_but_two_gpus_are_none() {
        assert_eq!(single_gpu_reading(&[47.0]), Some(47.0));
        // One GPU listed once per display output.
        assert_eq!(single_gpu_reading(&[43.0, 43.0, 44.0, 43.0, 43.0, 43.0]), Some(43.0));
        // Two different cores: the sample belongs to neither in particular.
        assert_eq!(single_gpu_reading(&[43.0, 61.0]), None);
        assert_eq!(single_gpu_reading(&[]), None);
    }
}
