use windows::core::{HRESULT, PCWSTR};
use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteKeyValueW, RegOpenKeyExW, RegQueryValueExW,
    RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE,
    REG_SZ, REG_VALUE_TYPE,
};

const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const VALUE_NAME: &str = "Tahono Tray";

fn to_wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

fn is_file_not_found(error: &windows::core::Error) -> bool {
    error.code() == HRESULT((0x8007_0000 | ERROR_FILE_NOT_FOUND.0) as i32)
}

#[tauri::command]
pub fn get_run_on_startup() -> Result<bool, String> {
    let key_name = to_wide(RUN_KEY);
    let value_name = to_wide(VALUE_NAME);
    let mut key = HKEY::default();

    unsafe {
        if let Err(error) = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(key_name.as_ptr()),
            0,
            KEY_READ,
            &mut key,
        ) {
            if is_file_not_found(&error) {
                return Ok(false);
            }
            return Err(format!("Failed to open startup settings: {error}"));
        }

        let mut value_type = REG_VALUE_TYPE(0);
        let mut value = vec![0u8; 32 * 1024];
        let mut value_size = value.len() as u32;
        let query_result = RegQueryValueExW(
            key,
            PCWSTR(value_name.as_ptr()),
            None,
            Some(&mut value_type),
            Some(value.as_mut_ptr()),
            Some(&mut value_size),
        );
        let close_result = RegCloseKey(key);

        match query_result {
            Ok(()) if value_type == REG_SZ => {
                close_result
                    .map_err(|error| format!("Failed to close startup settings: {error}"))?;
                Ok(true)
            }
            Ok(()) => {
                close_result
                    .map_err(|error| format!("Failed to close startup settings: {error}"))?;
                Err("Startup setting has an unexpected registry value type".to_string())
            }
            Err(error) if is_file_not_found(&error) => {
                close_result.map_err(|close_error| {
                    format!("Failed to close startup settings: {close_error}")
                })?;
                Ok(false)
            }
            Err(error) => {
                close_result.map_err(|close_error| {
                    format!("Failed to close startup settings: {close_error}")
                })?;
                Err(format!("Failed to read startup settings: {error}"))
            }
        }
    }
}

#[tauri::command]
pub fn set_run_on_startup(enabled: bool) -> Result<(), String> {
    if enabled && cfg!(debug_assertions) {
        return Err("Run on startup can only be enabled in a release build.".to_string());
    }

    let key_name = to_wide(RUN_KEY);
    let value_name = to_wide(VALUE_NAME);

    unsafe {
        if enabled {
            let executable = std::env::current_exe()
                .map_err(|error| format!("Failed to locate the application executable: {error}"))?;
            let command = to_wide(&format!("\"{}\"", executable.display()));
            let command_bytes: Vec<u8> =
                command.iter().flat_map(|unit| unit.to_le_bytes()).collect();
            let mut key = HKEY::default();
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(key_name.as_ptr()),
                0,
                PCWSTR::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE,
                None,
                &mut key,
                None,
            )
            .map_err(|error| format!("Failed to open startup settings: {error}"))?;

            let write_result = RegSetValueExW(
                key,
                PCWSTR(value_name.as_ptr()),
                0,
                REG_SZ,
                Some(&command_bytes),
            );
            let close_result = RegCloseKey(key);
            write_result.map_err(|error| format!("Failed to save startup setting: {error}"))?;
            close_result.map_err(|error| format!("Failed to close startup settings: {error}"))?;
            Ok(())
        } else {
            match RegDeleteKeyValueW(
                HKEY_CURRENT_USER,
                PCWSTR(key_name.as_ptr()),
                PCWSTR(value_name.as_ptr()),
            ) {
                Ok(()) => Ok(()),
                Err(error) if is_file_not_found(&error) => Ok(()),
                Err(error) => Err(format!("Failed to remove startup setting: {error}")),
            }
        }
    }
}
