use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use windows::Win32::System::Variant::VARIANT;

use crate::clr::{self, ManagedType, Runtime};

const MAX_ITEMS: usize = 512;
const MAX_DEPTH: usize = 8;
const LIBRARY_VERSION: &str = "0.9.6.0";

pub struct Sensors<'a> {
    computer: VARIANT,
    computer_type: ManagedType,
    hardware_type: ManagedType,
    sensor_type: ManagedType,
    identifier_type: ManagedType,
    collection_type: ManagedType,
    list_type: ManagedType,
    pawnio_type: ManagedType,
    version_type: ManagedType,
    cpu_kind: i32,
    temperature_kind: i32,
    opened: bool,
    version: String,
    // CLR objects above must be released before their creating apartment is uninitialized.
    _runtime: Runtime<'a>,
}

impl<'a> Sensors<'a> {
    pub fn new(apartment: &'a clr::Apartment) -> Result<Self> {
        let path = std::env::current_exe()?
            .parent()
            .context("Missing helper directory")?
            .join("LibreHardwareMonitorLib.dll");
        let runtime = Runtime::new(apartment)?;
        let core = runtime.load("mscorlib")?;
        let library = runtime.load_file(&path)?;
        let assembly_name = clr::call(&library, "GetName", vec![])?;
        let name_type = clr::managed_type(&core, "System.Reflection.AssemblyName")?;
        let version_type = clr::managed_type(&core, "System.Version")?;
        let version = name_type.get("Version", &assembly_name)?;
        let version = clr::string(&version_type.method("ToString", &version, &[])?)?;
        ensure!(
            version == LIBRARY_VERSION,
            "Unexpected LibreHardwareMonitor version: {version}"
        );
        // COM marshals managed enums as integer values, losing their enum identity.
        // Resolve the named constants from this exact assembly instead of using ToString().
        let hardware_kind = clr::managed_type(&library, "LibreHardwareMonitor.Hardware.HardwareType")?;
        let sensor_kind = clr::managed_type(&library, "LibreHardwareMonitor.Hardware.SensorType")?;
        let cpu_kind = i32::try_from(&hardware_kind.static_field("Cpu")?)?;
        let temperature_kind = i32::try_from(&sensor_kind.static_field("Temperature")?)?;

        let computer = clr::call(
            &library,
            "CreateInstance",
            vec!["LibreHardwareMonitor.Hardware.Computer".into()],
        )?;
        let result = Self {
            computer,
            computer_type: clr::managed_type(&library, "LibreHardwareMonitor.Hardware.Computer")?,
            hardware_type: clr::managed_type(&library, "LibreHardwareMonitor.Hardware.IHardware")?,
            sensor_type: clr::managed_type(&library, "LibreHardwareMonitor.Hardware.ISensor")?,
            identifier_type: clr::managed_type(&library, "LibreHardwareMonitor.Hardware.Identifier")?,
            collection_type: clr::managed_type(&core, "System.Collections.ICollection")?,
            list_type: clr::managed_type(&core, "System.Collections.IList")?,
            pawnio_type: clr::managed_type(&library, "LibreHardwareMonitor.PawnIo.PawnIo")?,
            version_type,
            cpu_kind,
            temperature_kind,
            opened: false,
            version,
            _runtime: runtime,
        };
        result
            .computer_type
            .set("IsCpuEnabled", &result.computer, true.into())?;
        Ok(result)
    }

    pub fn self_test(&self) -> Result<&str> {
        ensure!(
            bool::try_from(&self.computer_type.get("IsCpuEnabled", &self.computer)?)?,
            "CPU flag was not set"
        );
        for name in [
            "IsBatteryEnabled",
            "IsControllerEnabled",
            "IsGpuEnabled",
            "IsMemoryEnabled",
            "IsMotherboardEnabled",
            "IsNetworkEnabled",
            "IsPowerMonitorEnabled",
            "IsPsuEnabled",
            "IsStorageEnabled",
        ] {
            ensure!(
                !bool::try_from(&self.computer_type.get(name, &self.computer)?)?,
                "{name} must remain disabled"
            );
        }
        ensure!(
            self.items(&self.computer_type.get("Hardware", &self.computer)?)?
                .is_empty(),
            "Self-test must not open hardware"
        );
        // Exercise the same indexed list, nullable value and string marshaling paths as sampling,
        // using only an in-memory collection. Computer.Open is deliberately not called.
        let core = self._runtime.load("mscorlib")?;
        let list_type = clr::managed_type(&core, "System.Collections.ArrayList")?;
        let list = clr::call(&core, "CreateInstance", vec!["System.Collections.ArrayList".into()])?;
        list_type.method("Add", &list, &[62.5_f32.into()])?;
        list_type.method("Add", &list, &[clr::null()])?;
        list_type.method("Add", &list, &["CPU Package".into()])?;
        let values = self.items(&list)?;
        ensure!(values.len() == 3, "Managed enumeration lost elements");
        ensure!(f64::try_from(&values[0])? == 62.5, "Managed float marshaling failed");
        ensure!(
            values[1].vt() == windows::Win32::System::Variant::VT_NULL,
            "Managed null marshaling failed"
        );
        ensure!(
            clr::string(&values[2])? == "CPU Package",
            "Managed string marshaling failed"
        );
        // PawnIo's static properties only read installation metadata from the registry.
        // Missing PawnIO must not prevent this driver-free self-test from succeeding.
        let _requirement = self.driver_requirement()?;
        Ok(&self.version)
    }

    pub fn driver_requirement(&self) -> Result<Option<String>> {
        if !bool::try_from(&self.pawnio_type.static_get("IsInstalled")?)? {
            return Ok(pawnio_requirement(None));
        }
        let version = self.pawnio_type.static_get("Version")?;
        let version = clr::string(&self.version_type.method("ToString", &version, &[])?)?;
        Ok(pawnio_requirement(Some(&version)))
    }

    /// Only the consent-gated serve path may call this method.
    pub fn open(&mut self) -> Result<()> {
        // Close is attempted even if Open fails after partially initializing the library.
        self.opened = true;
        self.computer_type.method("Open", &self.computer, &[])?;
        Ok(())
    }

    pub fn sample(&self) -> Result<(String, String, Vec<Value>)> {
        ensure!(self.opened, "Sensors have not been opened");
        let mut readings = Vec::new();
        let mut visited = 0;
        for hardware in self.items(&self.computer_type.get("Hardware", &self.computer)?)? {
            let kind = self.hardware_type.get("HardwareType", &hardware)?;
            if i32::try_from(&kind)? == self.cpu_kind {
                self.read_cpu(&hardware, 0, &mut visited, &mut readings)?;
            }
        }
        if !readings.is_empty() {
            return Ok(("ready".into(), String::new(), readings));
        }
        Ok((
            "no_sensor".into(),
            "LibreHardwareMonitor 0.9.6 found no usable CPU temperature sensor. \
             PawnIO may be unavailable or this CPU may not be supported."
                .into(),
            readings,
        ))
    }

    fn items(&self, value: &VARIANT) -> Result<Vec<VARIANT>> {
        // Non-generic IList works for both LHM's List<IHardware> and its arrays.
        // Returning List<T>'s boxed generic enumerator through COM is not supported.
        let count = i32::try_from(&self.collection_type.get("Count", value)?)?;
        ensure!(
            (0..=MAX_ITEMS as i32).contains(&count),
            "Managed collection exceeds the sensor limit"
        );
        (0..count)
            .map(|index| self.list_type.indexed("Item", value, index))
            .collect()
    }

    fn read_cpu(&self, hardware: &VARIANT, depth: usize, visited: &mut usize, readings: &mut Vec<Value>) -> Result<()> {
        ensure!(
            depth < MAX_DEPTH && *visited < MAX_ITEMS,
            "CPU sensor tree exceeds its bounds"
        );
        *visited += 1;
        self.hardware_type.method("Update", hardware, &[])?;
        for sensor in self.items(&self.hardware_type.get("Sensors", hardware)?)? {
            let kind = self.sensor_type.get("SensorType", &sensor)?;
            if i32::try_from(&kind)? != self.temperature_kind {
                continue;
            }
            let value = self.sensor_type.get("Value", &sensor)?;
            if value.is_empty() || value.vt() == windows::Win32::System::Variant::VT_NULL {
                continue;
            }
            let value = f64::try_from(&value)?;
            if !value.is_finite() || !(-20.0..=150.0).contains(&value) {
                continue;
            }
            ensure!(readings.len() < MAX_ITEMS, "Too many CPU temperature readings");
            let identifier = self.sensor_type.get("Identifier", &sensor)?;
            let identifier = clr::string(&self.identifier_type.method("ToString", &identifier, &[])?)?;
            let name = clr::string(&self.sensor_type.get("Name", &sensor)?)?;
            readings.push(json!({
                "SensorId": identifier, "Text": name, "Type": "Temperature", "RawValue": value,
            }));
        }
        for child in self.items(&self.hardware_type.get("SubHardware", hardware)?)? {
            self.read_cpu(&child, depth + 1, visited, readings)?;
        }
        Ok(())
    }
}

impl Drop for Sensors<'_> {
    fn drop(&mut self) {
        if self.opened
            && let Err(error) = self.computer_type.method("Close", &self.computer, &[])
        {
            eprintln!("Close CPU sensors: {error:#}");
        }
    }
}

fn pawnio_requirement(version: Option<&str>) -> Option<String> {
    let Some(version) = version else {
        return Some(
            "PawnIO is not installed. Install the official signed PawnIO driver from https://pawnio.eu/ \
             and enable CPU sensors again. OpenGG does not install drivers or change Windows security settings."
                .into(),
        );
    };
    let parts = version.split('.').map(str::parse::<u32>).collect::<Result<Vec<_>, _>>();
    match parts {
        Ok(parts) if (2..=4).contains(&parts.len()) && parts[0] >= 2 => None,
        Ok(parts) if (2..=4).contains(&parts.len()) => Some(format!(
            "PawnIO {version} is too old. Install PawnIO 2.0 or newer from https://pawnio.eu/ \
             and enable CPU sensors again."
        )),
        _ => Some(
            "PawnIO installation version is invalid. Reinstall the official signed driver from https://pawnio.eu/."
                .into(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_and_old_pawnio_versions_require_manual_setup() {
        let missing = pawnio_requirement(None).unwrap();
        assert!(missing.contains("not installed"));
        assert!(missing.contains("https://pawnio.eu/"));
        assert!(missing.contains("does not install drivers"));
        assert!(pawnio_requirement(Some("1.9.9")).unwrap().contains("too old"));
        assert!(pawnio_requirement(Some("2.0")).is_none());
        assert!(pawnio_requirement(Some("2.2.0.0")).is_none());
        assert!(pawnio_requirement(Some("10.0")).is_none());
    }

    #[test]
    fn malformed_pawnio_versions_are_not_accepted() {
        for version in ["", "unknown", "2", "2.invalid", "2.0.0.0.1", "-2.0"] {
            assert!(pawnio_requirement(Some(version)).unwrap().contains("invalid"));
        }
    }
}
