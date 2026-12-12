use windows::core::{GUID, PCWSTR, PWSTR, HRESULT, IUnknown_Vtbl, Interface, Type, ComInterface};
use windows::Win32::Media::Audio::{ eRender, ERole, eConsole, eMultimedia, eCommunications, IMMDeviceEnumerator, IMMDevice, MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ,
};
use windows::Win32::System::Com::StructuredStorage::{PROPVARIANT, PropVariantClear};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, PROPERTYKEY};
use windows::Win32::Foundation::RPC_E_CHANGED_MODE;

const PKEY_DEVICE_FRIENDLY_NAME: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
    pid: 14,
};

unsafe fn read_prop_string(var: &PROPVARIANT) -> Result<String, String> {
    let pw: PWSTR = var.Anonymous.Anonymous.Anonymous.pwszVal;
    if pw.is_null() {
        return Err("Device friendly name is null".to_string());
    }
    let mut len = 0usize;
    while *pw.0.add(len) != 0 {
        len += 1;
    }
    let slice = std::slice::from_raw_parts(pw.0, len);
    String::from_utf16(slice).map_err(|_| "Failed to convert device friendly name".to_string())
}

fn init_com() -> Result<bool, String> {
    unsafe {
        match CoInitializeEx(None, COINIT_MULTITHREADED) {
            Ok(_) => Ok(true),
            Err(e) if e.code() == RPC_E_CHANGED_MODE.into() => Ok(false),
            Err(e) => Err(format!("Failed to initialize COM: {e:?}")),
        }
    }
}

unsafe fn get_mmdevice_enumerator() -> Result<IMMDeviceEnumerator, String> {
    CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
        .map_err(|e| format!("Failed to create device enumerator: {e:?}"))
}

unsafe fn get_device_friendly_name(device: &IMMDevice) -> Result<String, String> {
    let props: IPropertyStore = device
        .OpenPropertyStore(STGM_READ)
        .map_err(|e| format!("Failed to open property store: {e:?}"))?;
    let mut varname: PROPVARIANT = props
        .GetValue(&PKEY_DEVICE_FRIENDLY_NAME)
        .map_err(|e| format!("Failed to get device friendly name: {e:?}"))?;
    let friendly = read_prop_string(&varname)?;
    PropVariantClear(&mut varname).ok();
    Ok(friendly)
}

#[tauri::command]
pub fn get_audio_devices() -> Result<Vec<String>, String> {
    unsafe {
        let com_initialized = init_com()?;
        let enumerator = get_mmdevice_enumerator()?;
        let collection = enumerator
            .EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)
            .map_err(|e| format!("Failed to enumerate devices: {e:?}"))?;
        let count = collection
            .GetCount()
            .map_err(|e| format!("Failed to get device count: {e:?}"))?;

        let mut names = Vec::new();
        for i in 0..count {
            let device = collection.Item(i)
                .map_err(|e| format!("Failed to get device {i}: {e:?}"))?;
            names.push(get_device_friendly_name(&device)?);
        }
        if com_initialized {
            CoUninitialize();
        }
        Ok(names)
    }
}

#[tauri::command]
pub fn get_current_device() -> Result<String, String> {
    unsafe {
        let com_initialized = init_com()?;
        let enumerator = get_mmdevice_enumerator()?;
        let device = enumerator
            .GetDefaultAudioEndpoint(eRender, eConsole)
            .map_err(|e| format!("Failed to get default audio endpoint: {e:?}"))?;
        let friendly = get_device_friendly_name(&device)?;
        if com_initialized {
            CoUninitialize();
        }
        Ok(friendly)
    }
}

#[tauri::command]
pub fn switch_to_device(device_name: String) -> Result<(), String> {
    unsafe {
        let com_initialized = init_com()?;
        let enumerator = get_mmdevice_enumerator()?;
        let collection = enumerator
            .EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)
            .map_err(|e| format!("Failed to enumerate devices: {e:?}"))?;
        let count = collection
            .GetCount()
            .map_err(|e| format!("Failed to get device count: {e:?}"))?;
        for i in 0..count {
            let device = collection.Item(i)
                .map_err(|e| format!("Failed to get device {i}: {e:?}"))?;
            let friendly = get_device_friendly_name(&device)?;
            if friendly != device_name {
                continue;
            }
            let id_pwstr = device.GetId()
                .map_err(|e| format!("Failed to get device id: {e:?}"))?;
            let device_id_pcw = PCWSTR(id_pwstr.0);

            let policy: IPolicyConfig = CoCreateInstance(&CLSID_POLICY_CONFIG, None, CLSCTX_ALL)
                .map_err(|e| format!("Failed to create policy config instance: {e:?}"))?;

            for role in [eConsole, eMultimedia, eCommunications] {
                policy
                    .set_default_endpoint(device_id_pcw, role)
                    .map_err(|e| format!("Failed to set default endpoint for role {role:?}: {e:?}"))?;
            }

            if com_initialized {
                CoUninitialize();
            }
            return Ok(());
        }

        if com_initialized {
            CoUninitialize();
        }
        Err("Device not found".to_string())
    }
}

const CLSID_POLICY_CONFIG: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
const IID_IPOLICY_CONFIG: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);


#[repr(C)]
struct IPolicyConfig_Vtbl {
    pub base__: IUnknown_Vtbl,
    pub get_mix_format:
        unsafe extern "system" fn(this: *mut ::core::ffi::c_void, pwstr_device_id: PCWSTR, pp_format: *mut *mut ::core::ffi::c_void) -> HRESULT,
    pub get_device_format:
        unsafe extern "system" fn(this: *mut ::core::ffi::c_void, pwstr_device_id: PCWSTR, b_default: bool, pp_format: *mut *mut ::core::ffi::c_void) -> HRESULT,
    pub reset_device_format:
        unsafe extern "system" fn(this: *mut ::core::ffi::c_void, pwstr_device_id: PCWSTR) -> HRESULT,
    pub set_device_format:
        unsafe extern "system" fn(this: *mut ::core::ffi::c_void, pwstr_device_id: PCWSTR, p_endpoint_format: *mut ::core::ffi::c_void, p_mix_format: *mut ::core::ffi::c_void) -> HRESULT,
    pub get_processing_period:
        unsafe extern "system" fn(this: *mut ::core::ffi::c_void, pwstr_device_id: PCWSTR, b_default: bool, pmft_default_period: *mut i64, pmft_minimum_period: *mut i64) -> HRESULT,
    pub set_processing_period:
        unsafe extern "system" fn(this: *mut ::core::ffi::c_void, pwstr_device_id: PCWSTR, pmft_period: *const i64) -> HRESULT,
    pub get_share_mode:
        unsafe extern "system" fn(this: *mut ::core::ffi::c_void, pwstr_device_id: PCWSTR, p_mode: *mut i32) -> HRESULT,
    pub set_share_mode:
        unsafe extern "system" fn(this: *mut ::core::ffi::c_void, pwstr_device_id: PCWSTR, mode: i32) -> HRESULT,
    pub get_property_value:
        unsafe extern "system" fn(this: *mut ::core::ffi::c_void, pwstr_device_id: PCWSTR, key: *const PROPERTYKEY, pv: *mut PROPVARIANT) -> HRESULT,
    pub set_property_value:
        unsafe extern "system" fn(this: *mut ::core::ffi::c_void, pwstr_device_id: PCWSTR, key: *const PROPERTYKEY, pv: *const PROPVARIANT) -> HRESULT,
    pub set_default_endpoint:
        unsafe extern "system" fn(this: *mut ::core::ffi::c_void, wsz_device_id: PCWSTR, role: ERole) -> HRESULT,
    pub set_endpoint_visibility:
        unsafe extern "system" fn(this: *mut ::core::ffi::c_void, pwstr_device_id: PCWSTR, visible: bool) -> HRESULT,
}

#[repr(transparent)]
#[derive(Clone)]
struct IPolicyConfig(::windows::core::IUnknown);

unsafe impl Interface for IPolicyConfig {
    type Vtable = IPolicyConfig_Vtbl;
}

unsafe impl ComInterface for IPolicyConfig {
    const IID: GUID = IID_IPOLICY_CONFIG;
}

impl IPolicyConfig {
    unsafe fn set_default_endpoint(&self, device_id: PCWSTR, role: ERole) -> windows::core::Result<()> {
        let raw = self.0.abi();
        let vtbl_ptr = *(raw as *const *const IPolicyConfig_Vtbl);
        let func = (*vtbl_ptr).set_default_endpoint;
        (func)(raw, device_id, role).ok()
    }
}