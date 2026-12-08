//! The CLR and its reflection objects stay on their creating COM apartment.

use anyhow::{Context, Result, bail};
use std::ffi::c_void;
use std::mem::ManuallyDrop;
use windows::Win32::System::ClrHosting::{CLRCreateInstance, ICLRMetaHost, ICLRRuntimeInfo, ICorRuntimeHost};
use windows::Win32::System::Com::{
    COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize, DISPATCH_METHOD, DISPATCH_PROPERTYGET, DISPPARAMS, EXCEPINFO,
    IDispatch, SAFEARRAY,
};
use windows::Win32::System::Ole::{SafeArrayCreateVector, SafeArrayPutElement};
use windows::Win32::System::Variant::{VARIANT, VARIANT_0, VARIANT_0_0, VARIANT_0_0_0, VT_ARRAY, VT_NULL, VT_VARIANT};
use windows::core::{BSTR, GUID, HRESULT, IUnknown, IUnknown_Vtbl, Interface, PCWSTR, w};

const META_HOST: GUID = GUID::from_u128(0x9280188d_0e8e_4867_b30c_7fa83884e8de);
const RUNTIME_HOST: GUID = GUID::from_u128(0xcb2f6723_ab3a_11d2_9c40_00c04fa30a3e);

pub struct Runtime<'a> {
    domain: AppDomain,
    _host: ICorRuntimeHost,
    _apartment: &'a Apartment,
}

impl<'a> Runtime<'a> {
    pub fn new(apartment: &'a Apartment) -> Result<Self> {
        Self::start(apartment)
    }

    fn start(apartment: &'a Apartment) -> Result<Self> {
        // SAFETY: fixed documented CLSID and typed IID; the binding owns returned interface references.
        let meta: ICLRMetaHost = unsafe { CLRCreateInstance(&META_HOST) }.context("Create CLR metahost")?;
        // SAFETY: the fixed NUL-terminated version selects the installed .NET Framework v4 CLR.
        let info: ICLRRuntimeInfo = unsafe { meta.GetRuntime(w!("v4.0.30319")) }?;
        // SAFETY: the runtime info is live and the requested CLSID/IID identify ICorRuntimeHost.
        let host: ICorRuntimeHost = unsafe { info.GetInterface(&RUNTIME_HOST) }?;
        // SAFETY: start the CLR in this dedicated helper process, without loading sensor hardware.
        unsafe { host.Start() }?;
        // SAFETY: the started host owns the default domain; the returned reference is independently owned.
        let domain = unsafe { host.GetDefaultDomain() }?.cast()?;
        Ok(Self {
            domain,
            _host: host,
            _apartment: apartment,
        })
    }

    pub fn load(&self, name: &str) -> Result<IDispatch> {
        let name = BSTR::from(name);
        let mut assembly = std::ptr::null_mut();
        // SAFETY: the queried _AppDomain interface uses mscorlib's published slot 44 for
        // Load(string). name is a live BSTR; assembly is writable, initially null output.
        unsafe { (self.domain.vtable().load)(self.domain.as_raw(), name.as_ptr(), &mut assembly) }
            .ok()
            .context("Load managed assembly")?;
        anyhow::ensure!(!assembly.is_null(), "CLR returned no assembly");
        // SAFETY: successful Load returned one owned _Assembly reference (IUnknown-compatible).
        let assembly = unsafe { IUnknown::from_raw(assembly) };
        Ok(assembly.cast()?)
    }

    pub fn load_file(&self, path: &std::path::Path) -> Result<IDispatch> {
        let core = self.load("mscorlib")?;
        let assembly = managed_type(&core, "System.Reflection.Assembly")?;
        let path = path.to_str().context("Managed library path is not Unicode")?;
        dispatch(&assembly.static_method("LoadFrom", &[path.into()])?)
    }
}

// _AppDomain and _Type are IUnknown interfaces, not IDispatch. Unused vtable slots
// retain their published positions and are never called. Slot numbers are verified
// against .NET Framework's mscorlib type library (Marshal.GetMethodInfoForComSlot).
// Interface contracts: Microsoft reference source, system/iappdomain.cs and
// system/reflection/cominterfaces.cs; these GUID-specific COM layouts are immutable.
windows::core::imp::define_interface!(AppDomain, AppDomainVtable, 0x05f696dc_2b29_3663_ad8b_c4389cf2a713);
#[repr(C)]
pub struct AppDomainVtable {
    base: IUnknown_Vtbl,
    unused: [usize; 41],
    load: unsafe extern "system" fn(*mut c_void, *const u16, *mut *mut c_void) -> HRESULT,
}

windows::core::imp::define_interface!(ManagedType, ManagedTypeVtable, 0xbca8b44d_aad6_3a86_8ab7_03349f4f2da2);
#[repr(C)]
pub struct ManagedTypeVtable {
    base: IUnknown_Vtbl,
    unused: [usize; 54],
    invoke: unsafe extern "system" fn(
        *mut c_void,
        *const u16,
        i32,
        *mut c_void,
        ManuallyDrop<VARIANT>,
        *mut SAFEARRAY,
        *mut VARIANT,
    ) -> HRESULT,
}

pub fn managed_type(assembly: &IDispatch, name: &str) -> Result<ManagedType> {
    let value = call(assembly, "GetType_2", vec![name.into()])?;
    let unknown = if let Ok(value) = IUnknown::try_from(&value) {
        value
    } else {
        dispatch(&value)?.cast()?
    };
    Ok(unknown.cast()?)
}

impl ManagedType {
    pub fn method(&self, name: &str, target: &VARIANT, args: &[VARIANT]) -> Result<VARIANT> {
        self.invoke(name, 0x114, target, args) // InvokeMethod | Public | Instance
    }

    pub fn static_method(&self, name: &str, args: &[VARIANT]) -> Result<VARIANT> {
        self.invoke(name, 0x118, &null(), args) // InvokeMethod | Public | Static
    }

    pub fn static_field(&self, name: &str) -> Result<VARIANT> {
        self.invoke(name, 0x418, &null(), &[]) // GetField | Public | Static
    }

    pub fn static_get(&self, name: &str) -> Result<VARIANT> {
        self.invoke(name, 0x1018, &null(), &[]) // GetProperty | Public | Static
    }

    pub fn get(&self, name: &str, target: &VARIANT) -> Result<VARIANT> {
        self.invoke(name, 0x1014, target, &[]) // GetProperty | Public | Instance
    }

    pub fn indexed(&self, name: &str, target: &VARIANT, index: i32) -> Result<VARIANT> {
        self.invoke(name, 0x1014, target, &[index.into()])
    }

    pub fn set(&self, name: &str, target: &VARIANT, value: VARIANT) -> Result<()> {
        self.invoke(name, 0x2014, target, &[value])?; // SetProperty | Public | Instance
        Ok(())
    }

    fn invoke(&self, name: &str, flags: i32, target: &VARIANT, args: &[VARIANT]) -> Result<VARIANT> {
        let name = BSTR::from(name);
        let args = arguments(args)?;
        // SAFETY: arguments() returns VT_ARRAY | VT_VARIANT, whose parray stays owned by args.
        let array = unsafe { args.Anonymous.Anonymous.Anonymous.parray };
        let mut result = VARIANT::default();
        // SAFETY: the queried _Type interface uses published slot 57 for InvokeMember's
        // five-argument overload. target is borrowed via a non-dropping shallow ABI copy,
        // argument SAFEARRAY and BSTR live for the call; only initialized output is writable.
        unsafe {
            (self.vtable().invoke)(
                self.as_raw(),
                name.as_ptr(),
                flags,
                std::ptr::null_mut(),
                ManuallyDrop::new(std::ptr::read(target)),
                array,
                &mut result,
            )
        }
        .ok()
        .with_context(|| format!("Reflect managed member {name}"))?;
        Ok(result)
    }
}

pub struct Apartment(std::marker::PhantomData<std::rc::Rc<()>>);

impl Apartment {
    pub fn new() -> Result<Self> {
        // SAFETY: initialization is balanced by this thread-bound guard after all CLR locals drop.
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok()?;
        Ok(Self(std::marker::PhantomData))
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: all Runtime COM fields have already been dropped on their creating thread.
        // This guard balances exactly one successful CoInitializeEx, including error paths.
        unsafe { CoUninitialize() };
    }
}

pub fn dispatch(value: &VARIANT) -> Result<IDispatch> {
    if let Ok(value) = IDispatch::try_from(value) {
        return Ok(value);
    }
    Ok(IUnknown::try_from(value)?.cast()?)
}

pub fn string(value: &VARIANT) -> Result<String> {
    Ok(BSTR::try_from(value)?.to_string())
}

pub fn null() -> VARIANT {
    VARIANT {
        Anonymous: VARIANT_0 {
            Anonymous: ManuallyDrop::new(VARIANT_0_0 {
                vt: VT_NULL,
                ..Default::default()
            }),
        },
    }
}

pub fn arguments(values: &[VARIANT]) -> Result<VARIANT> {
    let count = values.len().try_into()?;
    // SAFETY: a new one-dimensional SAFEARRAY of initialized VARIANT elements is returned.
    let array = unsafe { SafeArrayCreateVector(VT_VARIANT, 0, count) };
    if array.is_null() {
        bail!("Allocate reflection arguments");
    }
    let result = VARIANT {
        Anonymous: VARIANT_0 {
            Anonymous: ManuallyDrop::new(VARIANT_0_0 {
                vt: VT_ARRAY | VT_VARIANT,
                Anonymous: VARIANT_0_0_0 { parray: array },
                ..Default::default()
            }),
        },
    };
    for (index, value) in values.iter().enumerate() {
        let index = i32::try_from(index)?;
        // SAFETY: array has count VARIANT elements, index is in bounds, and PutElement copies
        // the live value. result owns the SAFEARRAY and clears it on every exit path.
        unsafe { SafeArrayPutElement(array, &index, (value as *const VARIANT).cast()) }?;
    }
    Ok(result)
}

pub fn call(object: &IDispatch, name: &str, mut args: Vec<VARIANT>) -> Result<VARIANT> {
    let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
    let mut id = 0;
    // SAFETY: object is apartment-local and live; one NUL-terminated name and writable DISPID are provided.
    unsafe { object.GetIDsOfNames(&GUID::zeroed(), &PCWSTR(wide.as_ptr()), 1, 0, &mut id) }
        .with_context(|| format!("Resolve managed member {name}"))?;
    args.reverse();
    let params = DISPPARAMS {
        rgvarg: args.as_mut_ptr(),
        cArgs: args.len().try_into()?,
        ..Default::default()
    };
    let mut result = VARIANT::default();
    let mut exception = EXCEPINFO::default();
    // SAFETY: argument VARIANTs live for the synchronous call, in COM's reverse order.
    // Output VARIANT and EXCEPINFO are initialized, independently owned, and remain writable.
    let status = unsafe {
        object.Invoke(
            id,
            &GUID::zeroed(),
            0,
            DISPATCH_METHOD | DISPATCH_PROPERTYGET,
            &params,
            Some(&mut result),
            Some(&mut exception),
            None,
        )
    };
    let detail = exception.bstrDescription.to_string();
    // SAFETY: EXCEPINFO owns the three BSTRs written by Invoke; each is released exactly once.
    unsafe {
        ManuallyDrop::drop(&mut exception.bstrSource);
        ManuallyDrop::drop(&mut exception.bstrDescription);
        ManuallyDrop::drop(&mut exception.bstrHelpFile);
    }
    status.with_context(|| format!("Invoke managed member {name}: {detail}"))?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts_clr_and_invokes_instance_and_static_members_without_hardware() {
        let apartment = Apartment::new().unwrap();
        let runtime = Runtime::new(&apartment).unwrap();
        let assembly = runtime.load("mscorlib").unwrap();
        let version = managed_type(&assembly, "System.Version").unwrap();
        let value = call(&assembly, "CreateInstance", vec!["System.Version".into()]).unwrap();
        assert_eq!(
            string(&version.method("ToString", &value, &[]).unwrap()).unwrap(),
            "0.0"
        );
        let parsed = version.static_method("Parse", &["1.2.3".into()]).unwrap();
        assert_eq!(i32::try_from(&version.get("Major", &parsed).unwrap()).unwrap(), 1);
        assert_eq!(
            string(&version.method("ToString", &parsed, &[]).unwrap()).unwrap(),
            "1.2.3"
        );
        assert!(version.method("MissingMethod", &parsed, &[]).is_err());
        assert!(version.static_method("Parse", &["not-a-version".into()]).is_err());
    }

    #[test]
    fn reflection_abi_slots_match_the_framework_type_library() {
        assert_eq!(
            std::mem::offset_of!(AppDomainVtable, load),
            44 * std::mem::size_of::<usize>()
        );
        assert_eq!(
            std::mem::offset_of!(ManagedTypeVtable, invoke),
            57 * std::mem::size_of::<usize>()
        );
    }
}
