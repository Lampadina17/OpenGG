//! Vendor-neutral Windows telemetry: DXGI identities and PDH performance counters.
//! No GG, shell processes, administrator privileges or sensor drivers are required.

use std::collections::HashMap;
use std::mem::{size_of, size_of_val};
use std::ptr;

use ::windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1};
use windows_sys::Win32::System::Performance::{
    PDH_CSTATUS_NEW_DATA, PDH_CSTATUS_VALID_DATA, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER,
    PDH_MORE_DATA, PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW,
    PdhOpenQueryW,
};

use super::{GpuAdapter, GpuStats, GpuVendor, adl};

#[derive(Debug)]
struct Adapter {
    info: GpuAdapter,
    dedicated: u64,
    shared: u64,
}

/// Handles are kept as opaque integers, not dereferenced. The owning query is
/// never cloned; its enclosing Mutex serializes calls across sampler threads.
#[derive(Debug)]
struct Query {
    handle: usize,
}

impl Query {
    fn new() -> Option<Self> {
        let mut handle = ptr::null_mut();
        // SAFETY: null requests the live local source; handle points to writable storage.
        let status = unsafe { PdhOpenQueryW(ptr::null(), 0, &mut handle) };
        if status != 0 || handle.is_null() {
            return None;
        }
        Some(Self {
            handle: handle as usize,
        })
    }

    fn counter(&self, path: &str) -> Option<usize> {
        let wide: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
        let mut counter = ptr::null_mut();
        // SAFETY: the query is owned and live, wide is NUL-terminated, output is writable.
        let status = unsafe { PdhAddEnglishCounterW(self.handle as _, wide.as_ptr(), 0, &mut counter) };
        (status == 0 && !counter.is_null()).then_some(counter as usize)
    }

    fn collect(&self) -> bool {
        // SAFETY: this query is live and caller access is serialized by the probe's Mutex.
        unsafe { PdhCollectQueryData(self.handle as _) == 0 }
    }
}

impl Drop for Query {
    fn drop(&mut self) {
        // SAFETY: sole owning query handle; counters are owned by it and never used after Drop.
        let status = unsafe { PdhCloseQuery(self.handle as _) };
        if status != 0 {
            tracing::debug!("PDH query close failed: 0x{status:08x}");
        }
    }
}

#[derive(Debug)]
pub(super) struct WindowsProbe {
    query: Query,
    engines: usize,
    dedicated: Option<usize>,
    shared: Option<usize>,
    adapters: Vec<Adapter>,
}

impl WindowsProbe {
    pub(super) fn new() -> Option<Self> {
        let adapters = enumerate();
        if adapters.is_empty() {
            return None;
        }
        let query = Query::new()?;
        let engines = query.counter(r"\GPU Engine(*)\Utilization Percentage")?;
        let dedicated = query.counter(r"\GPU Adapter Memory(*)\Dedicated Usage");
        let shared = query.counter(r"\GPU Adapter Memory(*)\Shared Usage");
        // Prime rate counters. The caller samples again after its normal polling interval.
        query.collect();
        Some(Self {
            query,
            engines,
            dedicated,
            shared,
            adapters,
        })
    }

    pub(super) fn adapters(&self) -> Vec<GpuAdapter> {
        self.adapters.iter().map(|adapter| adapter.info.clone()).collect()
    }

    pub(super) fn sample(&mut self, selected: Option<&str>) -> Option<GpuStats> {
        self.adapters = enumerate();
        if !self.query.collect() {
            return None;
        }
        let loads = aggregate_loads(&counter_values(self.engines)?);
        let dedicated = self.dedicated.and_then(counter_values).unwrap_or_default();
        let shared = self.shared.and_then(counter_values).unwrap_or_default();
        let adapter = if let Some(id) = selected {
            self.adapters.iter().find(|adapter| adapter.info.id == id)?
        } else {
            // Do not combine percentages or memory from different GPUs.
            self.adapters.iter().max_by(|left, right| {
                loads
                    .get(&left.info.id)
                    .copied()
                    .unwrap_or(-1.0)
                    .total_cmp(&loads.get(&right.info.id).copied().unwrap_or(-1.0))
                    .then(left.dedicated.cmp(&right.dedicated))
            })?
        };
        let used = |values: &[(String, f64)]| {
            let matching: Vec<_> = values
                .iter()
                .filter(|(name, _)| instance_id(name).as_deref() == Some(adapter.info.id.as_str()))
                .map(|(_, value)| *value)
                .collect();
            (!matching.is_empty()).then(|| matching.iter().sum::<f64>() as u64)
        };
        // UMA adapters advertise a small reserved segment and a larger shared
        // budget. Report that budget as GPU memory, not as dedicated VRAM.
        let uma = adapter.dedicated < 512 * 1024 * 1024;
        let memory_used_bytes = if uma {
            used(&shared).map(|value| value.saturating_add(used(&dedicated).unwrap_or(0)))
        } else {
            used(&dedicated)
        };
        // Only the AMD core has a read-only user-mode temperature source here:
        // the ADL library of the display driver. It indexes its own adapter list
        // and carries no LUID, so a reading is taken only when the machine shows
        // a single AMD adapter.
        let amd_adapters = self
            .adapters
            .iter()
            .filter(|adapter| adapter.info.vendor == GpuVendor::Amd)
            .count();
        let temperature_c = match adapter.info.vendor {
            GpuVendor::Amd => adl::temperature_c(amd_adapters),
            _ => None,
        };
        Some(GpuStats {
            vendor: adapter.info.vendor,
            name: adapter.info.name.clone(),
            usage_percent: loads.get(&adapter.info.id).copied(),
            temperature_c,
            clock_mhz: None,
            memory_used_bytes,
            memory_total_bytes: Some(if uma {
                adapter.shared.saturating_add(adapter.dedicated)
            } else {
                adapter.dedicated
            }),
        })
    }
}

fn enumerate() -> Vec<Adapter> {
    // SAFETY: requests the standard DXGI factory; the returned COM interface owns its reference.
    let Ok(factory) = (unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }) else {
        return Vec::new();
    };
    let mut adapters = Vec::new();
    for index in 0..128 {
        // SAFETY: factory is a live owned interface; out-of-range indexes return an error.
        let Ok(adapter) = (unsafe { factory.EnumAdapters1(index) }) else {
            break;
        };
        // SAFETY: adapter is a live owned interface; the API initializes the returned descriptor.
        let Ok(desc) = (unsafe { adapter.GetDesc1() }) else {
            continue;
        };
        if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
            continue;
        }
        let end = desc
            .Description
            .iter()
            .position(|word| *word == 0)
            .unwrap_or(desc.Description.len());
        adapters.push(Adapter {
            info: GpuAdapter {
                id: format!(
                    "{:08x}:{:08x}",
                    desc.AdapterLuid.HighPart as u32, desc.AdapterLuid.LowPart
                ),
                name: String::from_utf16_lossy(&desc.Description[..end]),
                vendor: match desc.VendorId {
                    0x1002 => GpuVendor::Amd,
                    0x8086 => GpuVendor::Intel,
                    0x10de => GpuVendor::Nvidia,
                    _ => GpuVendor::Unknown,
                },
            },
            dedicated: desc.DedicatedVideoMemory as u64,
            shared: desc.SharedSystemMemory as u64,
        });
    }
    adapters
}

fn instance_id(name: &str) -> Option<String> {
    let start = name.find("luid_")?;
    let mut parts = name[start + 5..].split('_');
    let high = u32::from_str_radix(parts.next()?.strip_prefix("0x")?, 16).ok()?;
    let low = u32::from_str_radix(parts.next()?.strip_prefix("0x")?, 16).ok()?;
    Some(format!("{high:08x}:{low:08x}"))
}

fn aggregate_loads(values: &[(String, f64)]) -> HashMap<String, f32> {
    let mut engines: HashMap<(String, String), f64> = HashMap::new();
    for (name, value) in values {
        if !value.is_finite() || *value < 0.0 {
            continue;
        }
        let Some(adapter) = instance_id(name) else { continue };
        let Some(start) = name.find("_phys_") else { continue };
        let rest = &name[start..];
        let Some(end) = rest.find("_engtype_") else { continue };
        // Sum processes sharing one physical engine; take the busiest engine,
        // not the sum of unrelated 3D/copy/video engines.
        *engines.entry((adapter, rest[..end].to_string())).or_default() += value;
    }
    let mut loads: HashMap<String, f32> = HashMap::new();
    for ((adapter, _), value) in engines {
        let load = value.clamp(0.0, 100.0) as f32;
        loads
            .entry(adapter)
            .and_modify(|current| *current = current.max(load))
            .or_insert(load);
    }
    loads
}

fn counter_values(counter: usize) -> Option<Vec<(String, f64)>> {
    let mut needed = 0;
    let mut count = 0;
    // SAFETY: counter belongs to the live query; null buffer requests its required size.
    let status = unsafe {
        PdhGetFormattedCounterArrayW(
            counter as PDH_HCOUNTER,
            PDH_FMT_DOUBLE,
            &mut needed,
            &mut count,
            ptr::null_mut(),
        )
    };
    if status != PDH_MORE_DATA {
        return None;
    }
    for _ in 0..3 {
        if needed == 0 || needed > 16 * 1024 * 1024 {
            return None;
        }
        // u64 storage satisfies both the struct's and UTF-16 strings' alignment.
        let mut buffer = vec![0u64; (needed as usize).div_ceil(size_of::<u64>())];
        let allocated = size_of_val(buffer.as_slice());
        let mut bytes = allocated as u32;
        // SAFETY: buffer is aligned, initialized and writable for bytes; output counts are writable.
        let status = unsafe {
            PdhGetFormattedCounterArrayW(
                counter as _,
                PDH_FMT_DOUBLE,
                &mut bytes,
                &mut count,
                buffer.as_mut_ptr().cast(),
            )
        };
        if status == PDH_MORE_DATA {
            needed = bytes;
            continue;
        }
        if status != 0 || (count as usize).checked_mul(size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>())? > allocated {
            return None;
        }
        let mut values = Vec::new();
        for index in 0..count as usize {
            // SAFETY: successful PDH call initialized count entries; the bounds were checked above.
            let item = unsafe { *buffer.as_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>().add(index) };
            if !matches!(item.FmtValue.CStatus, PDH_CSTATUS_VALID_DATA | PDH_CSTATUS_NEW_DATA) {
                continue;
            }
            let offset = (item.szName as usize).checked_sub(buffer.as_ptr() as usize)?;
            if offset >= allocated || offset % 2 != 0 {
                return None;
            }
            // SAFETY: offset is aligned and within this initialized buffer; slice length is bounded by it.
            let words = unsafe {
                std::slice::from_raw_parts(
                    buffer.as_ptr().cast::<u8>().add(offset).cast::<u16>(),
                    (allocated - offset) / 2,
                )
            };
            let end = words.iter().position(|word| *word == 0)?;
            // SAFETY: PDH_FMT_DOUBLE was requested and the value's status confirms initialized data.
            let value = unsafe { item.FmtValue.Anonymous.doubleValue };
            if value.is_finite() && value >= 0.0 {
                values.push((String::from_utf16_lossy(&words[..end]), value));
            }
        }
        return Some(values);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn processes_are_summed_per_engine_not_across_engines_or_adapters() {
        let values = vec![
            (
                "pid_1_luid_0x00000000_0x00000001_phys_0_eng_0_engtype_3D".to_string(),
                20.0,
            ),
            (
                "pid_2_luid_0x00000000_0x00000001_phys_0_eng_0_engtype_3D".to_string(),
                30.0,
            ),
            (
                "pid_2_luid_0x00000000_0x00000001_phys_0_eng_1_engtype_Copy".to_string(),
                40.0,
            ),
            (
                "pid_3_luid_0x00000000_0x00000002_phys_0_eng_0_engtype_3D".to_string(),
                10.0,
            ),
        ];
        let loads = aggregate_loads(&values);
        assert_eq!(loads["00000000:00000001"], 50.0);
        assert_eq!(loads["00000000:00000002"], 10.0);
    }

    #[test]
    fn invalid_instances_and_nonfinite_values_are_not_zero_samples() {
        assert_eq!(
            instance_id("luid_0xFFFFFFFF_0x00001234_phys_0").as_deref(),
            Some("ffffffff:00001234")
        );
        assert!(instance_id("pid_123_not_an_adapter").is_none());
        assert!(aggregate_loads(&[("bad".to_string(), f64::NAN)]).is_empty());
    }
}
