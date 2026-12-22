#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app_logging;
mod commands;
mod startup;
use app_logging::{get_app_log_mode, set_app_log_mode, write_app_log, AppLogState};
use commands::{get_audio_devices, get_current_device, switch_to_device};
use startup::{get_run_on_startup, set_run_on_startup};

use tauri::Emitter; 
use tauri::image::Image;
use tauri::menu::{MenuBuilder, MenuItemBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent, TrayIcon};
use tauri::Manager;
use tauri_plugin_log::{Target, TargetKind};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Cursor;
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::Mutex;
use windows::core::PCWSTR;
use windows::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, REG_DWORD,
    REG_VALUE_TYPE,
};
use std::ffi::OsString;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;

const GITHUB_RELEASES_API_URL: &str =
    "https://api.github.com/repos/windsywinds/tahono-tray/releases/latest";

#[derive(serde::Deserialize)]
struct GitHubRelease {
    tag_name: String,
    assets: Vec<GitHubReleaseAsset>,
}

#[derive(serde::Deserialize)]
struct GitHubReleaseAsset {
    name: String,
    browser_download_url: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InstalledPackageKind {
    Nsis,
    MsiPerUser,
    MsiPerMachine,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum TrayIconColor {
    Auto,
    Black,
    White,
}

impl TrayIconColor {
    fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Black => "black",
            Self::White => "white",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        match value {
            "auto" => Some(Self::Auto),
            "black" => Some(Self::Black),
            "white" => Some(Self::White),
            _ => None,
        }
    }
}

#[derive(Clone)]
struct AppIcons {
    headphones_black: Image<'static>,
    headphones_white: Image<'static>,
    speaker_black: Image<'static>,
    speaker_white: Image<'static>,
}

struct TrayIconPreference {
    color: Mutex<TrayIconColor>,
    config_path: PathBuf,
}

// Managed state to track the active device globally across threads
struct ActiveDeviceState(Mutex<String>);

struct ValidDevicesState {
    devices: Mutex<Vec<String>>,
    config_path: PathBuf,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "lowercase")]
enum DeviceType {
    Headphones,
    #[default]
    Speakers,
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "lowercase")]
enum AppTheme {
    Dark,
    Light,
}

impl AppTheme {
    fn parse(value: &str) -> Option<Self> {
        match value {
            "dark" => Some(Self::Dark),
            "light" => Some(Self::Light),
            _ => None,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
        }
    }

    fn as_tauri_theme(self) -> tauri::Theme {
        match self {
            Self::Dark => tauri::Theme::Dark,
            Self::Light => tauri::Theme::Light,
        }
    }
}

struct AppThemePreference {
    theme: Mutex<Option<AppTheme>>,
    config_path: PathBuf,
}

struct DeviceTypesState {
    device_types: Mutex<HashMap<String, DeviceType>>,
    config_path: PathBuf,
}

#[derive(Clone, serde::Deserialize, serde::Serialize)]
struct HotkeyConfiguration {
    id: String,
    macro_keys: String,
    action: String,
    target: String,
}

struct HotkeyRuntimeData {
    configurations: Vec<HotkeyConfiguration>,
    actions: HashMap<u32, HotkeyConfiguration>,
}

struct HotkeyRuntimeState {
    config_path: PathBuf,
    update_lock: Mutex<()>,
    data: Mutex<HotkeyRuntimeData>,
}

fn parse_hotkey(macro_keys: &str) -> Result<Shortcut, String> {
    let accelerator = macro_keys
        .split('+')
        .map(str::trim)
        .collect::<Vec<_>>()
        .join("+");
    Shortcut::from_str(&accelerator)
        .map_err(|error| format!("Invalid hotkey \"{macro_keys}\": {error}"))
}

fn prepare_hotkeys(
    configurations: &[HotkeyConfiguration],
) -> Result<(Vec<Shortcut>, HashMap<u32, HotkeyConfiguration>), String> {
    let mut shortcuts = Vec::with_capacity(configurations.len());
    let mut actions = HashMap::with_capacity(configurations.len());
    let mut shortcut_ids = HashSet::with_capacity(configurations.len());

    for configuration in configurations {
        match configuration.action.as_str() {
            "cycle" => {}
            "change_to" if configuration.target.trim().is_empty() => {
                return Err("A target device is required for Change to.".to_string());
            }
            "change_to" => {}
            _ => return Err("Unsupported hotkey action.".to_string()),
        }

        let shortcut = parse_hotkey(&configuration.macro_keys)?;
        if !shortcut_ids.insert(shortcut.id()) {
            return Err(format!(
                "The hotkey \"{}\" is configured more than once.",
                configuration.macro_keys
            ));
        }

        shortcuts.push(shortcut);
        actions.insert(shortcut.id(), configuration.clone());
    }

    Ok((shortcuts, actions))
}

fn restore_hotkey_registrations(
    app_handle: &tauri::AppHandle,
    configurations: &[HotkeyConfiguration],
) -> Result<(), String> {
    let (shortcuts, _) = prepare_hotkeys(configurations)?;
    let manager = app_handle.global_shortcut();
    manager
        .unregister_all()
        .map_err(|error| format!("Could not clear global hotkeys: {error}"))?;

    for shortcut in shortcuts {
        manager
            .register(shortcut)
            .map_err(|error| format!("Could not restore a global hotkey: {error}"))?;
    }
    Ok(())
}

#[tauri::command]
fn get_hotkey_configurations(
    app_handle: tauri::AppHandle,
) -> Result<Vec<HotkeyConfiguration>, String> {
    let state = app_handle
        .try_state::<HotkeyRuntimeState>()
        .ok_or_else(|| "Hotkey configuration state is unavailable.".to_string())?;
    state
        .data
        .lock()
        .map(|data| data.configurations.clone())
        .map_err(|_| "Could not access saved hotkey configurations.".to_string())
}

#[tauri::command]
fn set_hotkey_configurations(
    app_handle: tauri::AppHandle,
    configurations: Vec<HotkeyConfiguration>,
) -> Result<(), String> {
    let state = app_handle
        .try_state::<HotkeyRuntimeState>()
        .ok_or_else(|| "Hotkey configuration state is unavailable.".to_string())?;
    let _update_guard = state
        .update_lock
        .lock()
        .map_err(|_| "Could not update global hotkeys.".to_string())?;
    let (shortcuts, actions) = prepare_hotkeys(&configurations)?;
    let previous_configurations = state
        .data
        .lock()
        .map_err(|_| "Could not access saved hotkey configurations.".to_string())?
        .configurations
        .clone();
    let manager = app_handle.global_shortcut();

    manager
        .unregister_all()
        .map_err(|error| format!("Could not replace global hotkeys: {error}"))?;
    for shortcut in shortcuts {
        if let Err(error) = manager.register(shortcut) {
            let restore_error =
                restore_hotkey_registrations(&app_handle, &previous_configurations).err();
            return Err(match restore_error {
                Some(restore_error) => {
                    format!("Could not register hotkey: {error}. {restore_error}")
                }
                None => format!("Could not register hotkey: {error}"),
            });
        }
    }

    let serialized = match serde_json::to_vec_pretty(&configurations) {
        Ok(serialized) => serialized,
        Err(error) => {
            let restore_error =
                restore_hotkey_registrations(&app_handle, &previous_configurations).err();
            return Err(match restore_error {
                Some(restore_error) => {
                    format!("Could not serialize hotkeys: {error}. {restore_error}")
                }
                None => format!("Could not serialize hotkeys: {error}"),
            });
        }
    };
    if let Err(error) = fs::write(&state.config_path, serialized) {
        let restore_error =
            restore_hotkey_registrations(&app_handle, &previous_configurations).err();
        return Err(match restore_error {
            Some(restore_error) => {
                format!("Could not save hotkeys: {error}. {restore_error}")
            }
            None => format!("Could not save hotkeys: {error}"),
        });
    }

    let mut data = state
        .data
        .lock()
        .map_err(|_| "Hotkeys were saved, but their runtime state is unavailable.".to_string())?;
    data.configurations = configurations;
    data.actions = actions;
    log::info!("Saved {} hotkey configuration(s)", data.configurations.len());
    Ok(())
}

#[tauri::command]
fn activate_saved_hotkeys(app_handle: tauri::AppHandle) -> Result<(), String> {
    let state = app_handle
        .try_state::<HotkeyRuntimeState>()
        .ok_or_else(|| "Hotkey configuration state is unavailable.".to_string())?;
    let _update_guard = state
        .update_lock
        .lock()
        .map_err(|_| "Could not activate saved hotkeys.".to_string())?;
    let configurations = state
        .data
        .lock()
        .map(|data| data.configurations.clone())
        .map_err(|_| "Could not access saved hotkey configurations.".to_string())?;
    let (shortcuts, _) = prepare_hotkeys(&configurations)?;
    let manager = app_handle.global_shortcut();
    manager
        .unregister_all()
        .map_err(|error| format!("Could not activate saved hotkeys: {error}"))?;

    for shortcut in shortcuts {
        if let Err(error) = manager.register(shortcut) {
            let _ = manager.unregister_all();
            return Err(format!("Could not activate a saved hotkey: {error}"));
        }
    }
    Ok(())
}

#[tauri::command]
fn get_valid_devices(app_handle: tauri::AppHandle) -> Result<Vec<String>, String> {
    let state = app_handle
        .try_state::<ValidDevicesState>()
        .ok_or_else(|| "Device selection state is unavailable".to_string())?;
    state
        .devices
        .lock()
        .map(|devices| devices.clone())
        .map_err(|_| "Failed to access device selection".to_string())
}

#[tauri::command]
fn set_valid_devices(
    app_handle: tauri::AppHandle,
    device_names: Vec<String>,
) -> Result<Vec<String>, String> {
    let available_devices = get_audio_devices()?;
    let mut selected_devices = Vec::new();
    for device in device_names {
        if available_devices.contains(&device) && !selected_devices.contains(&device) {
            selected_devices.push(device);
        }
    }

    let state = app_handle
        .try_state::<ValidDevicesState>()
        .ok_or_else(|| "Device selection state is unavailable".to_string())?;
    let config = serde_json::to_vec(&selected_devices)
        .map_err(|error| format!("Failed to serialize device selection: {error}"))?;
    fs::write(&state.config_path, config)
        .map_err(|error| format!("Failed to save device selection: {error}"))?;

    let mut devices = state
        .devices
        .lock()
        .map_err(|_| "Failed to access device selection".to_string())?;
    *devices = selected_devices.clone();
    Ok(selected_devices)
}

#[tauri::command]
fn get_device_types(
    app_handle: tauri::AppHandle,
) -> Result<HashMap<String, DeviceType>, String> {
    let state = app_handle
        .try_state::<DeviceTypesState>()
        .ok_or_else(|| "Device type state is unavailable.".to_string())?;
    state
        .device_types
        .lock()
        .map(|device_types| device_types.clone())
        .map_err(|_| "Could not access device types.".to_string())
}

#[tauri::command]
fn set_device_type(
    app_handle: tauri::AppHandle,
    device_name: String,
    device_type: DeviceType,
) -> Result<String, String> {
    if !get_audio_devices()?.contains(&device_name) {
        return Err("The selected audio device is no longer available.".to_string());
    }

    let state = app_handle
        .try_state::<DeviceTypesState>()
        .ok_or_else(|| "Device type state is unavailable.".to_string())?;
    let mut device_types = state
        .device_types
        .lock()
        .map_err(|_| "Could not update device types.".to_string())?;
    let mut updated_device_types = device_types.clone();
    updated_device_types.insert(device_name.clone(), device_type);
    let config = serde_json::to_vec(&updated_device_types)
        .map_err(|error| format!("Could not serialize device types: {error}"))?;
    fs::write(&state.config_path, config)
        .map_err(|error| format!("Could not save device types: {error}"))?;
    *device_types = updated_device_types;
    drop(device_types);

    let active_device = app_handle
        .try_state::<ActiveDeviceState>()
        .ok_or_else(|| "Active device state is unavailable.".to_string())?;
    let active_device = active_device
        .0
        .lock()
        .map_err(|_| "Could not read the active audio device.".to_string())?
        .clone();
    if active_device == device_name {
        if let (Some(tray), Some(icons)) = (
            app_handle.tray_by_id("main_tray"),
            app_handle.try_state::<AppIcons>(),
        ) {
            update_tray_icon_by_name(
                &tray,
                &device_name,
                &icons,
                configured_tray_icon_color(&app_handle),
            )?;
        }
    }

    Ok(match device_type {
        DeviceType::Headphones => "headphones",
        DeviceType::Speakers => "speakers",
    }
    .to_string())
}

fn system_uses_light_theme() -> Result<bool, String> {
    let key_name: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let value_name: Vec<u16> = "SystemUsesLightTheme"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let mut key = HKEY::default();

    unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(key_name.as_ptr()),
            0,
            KEY_READ,
            &mut key,
        )
        .map_err(|error| format!("Could not open Windows theme settings: {error}"))?;

        let mut value_type = REG_VALUE_TYPE(0);
        let mut value = 0u32;
        let mut value_size = std::mem::size_of::<u32>() as u32;
        let query_result = RegQueryValueExW(
            key,
            PCWSTR(value_name.as_ptr()),
            None,
            Some(&mut value_type),
            Some((&mut value as *mut u32).cast()),
            Some(&mut value_size),
        );
        let close_result = RegCloseKey(key);

        query_result
            .map_err(|error| format!("Could not read Windows theme settings: {error}"))?;
        close_result
            .map_err(|error| format!("Could not close Windows theme settings: {error}"))?;

        if value_type != REG_DWORD || value_size != std::mem::size_of::<u32>() as u32 {
            return Err("Windows theme setting has an unexpected value format.".to_string());
        }

        Ok(value != 0)
    }
}

fn resolve_tray_icon_color(color: TrayIconColor) -> TrayIconColor {
    match color {
        TrayIconColor::Auto => match system_uses_light_theme() {
            Ok(system_uses_light_theme) => {
                tray_icon_color_for_system(color, system_uses_light_theme)
            }
            Err(error) => {
                log::error!("{error}");
                TrayIconColor::White
            }
        },
        color => color,
    }
}

fn tray_icon_color_for_system(
    preference: TrayIconColor,
    system_uses_light_theme: bool,
) -> TrayIconColor {
    match preference {
        TrayIconColor::Auto => automatic_tray_icon_color(system_uses_light_theme),
        color => color,
    }
}

fn automatic_tray_icon_color(system_uses_light_theme: bool) -> TrayIconColor {
    if system_uses_light_theme {
        TrayIconColor::Black
    } else {
        TrayIconColor::White
    }
}

fn update_tray_icon_by_name(
    tray: &TrayIcon,
    device_name: &str,
    icons: &AppIcons,
    color: TrayIconColor,
) -> Result<(), String> {
    let color = resolve_tray_icon_color(color);
    let device_types = tray
        .app_handle()
        .try_state::<DeviceTypesState>()
        .ok_or_else(|| "Device type state is unavailable.".to_string())?;
    let device_type = device_types
        .device_types
        .lock()
        .map_err(|_| "Could not access device types.".to_string())?
        .get(device_name)
        .copied()
        .unwrap_or_default();
    let icon = if device_type == DeviceType::Headphones {
        Some(match color {
            TrayIconColor::Black => icons.headphones_black.clone(),
            TrayIconColor::White | TrayIconColor::Auto => icons.headphones_white.clone(),
        })
    } else if device_type == DeviceType::Speakers {
        Some(match color {
            TrayIconColor::Black => icons.speaker_black.clone(),
            TrayIconColor::White | TrayIconColor::Auto => icons.speaker_white.clone(),
        })
    } else {
        tray.app_handle().default_window_icon().cloned()
    };

    if let Some(icon) = icon {
        tray.set_icon(Some(icon))
            .map_err(|error| format!("Could not update the tray icon: {error}"))?;
    }
    Ok(())
}

fn configured_tray_icon_color(app_handle: &tauri::AppHandle) -> TrayIconColor {
    let Some(state) = app_handle.try_state::<TrayIconPreference>() else {
        log::error!("Tray icon preference is unavailable; using Auto");
        return TrayIconColor::Auto;
    };

    let color = match state.color.lock() {
        Ok(color) => *color,
        Err(_) => {
            log::error!("Tray icon preference is inaccessible; using Auto");
            TrayIconColor::Auto
        }
    };
    color
}

fn play_confirmation_sound() {
    std::thread::spawn(|| {
        // Embed the audio file directly into the application binary at build time
        let audio_data = include_bytes!("../resources/switch.mp3");
        
        // Connect to the OS default audio output engine
        if let Ok((_stream, stream_handle)) = rodio::OutputStream::try_default() {
            if let Ok(sink) = rodio::Sink::try_new(&stream_handle) {
                let cursor = Cursor::new(audio_data);
                if let Ok(source) = rodio::Decoder::new(cursor) {
                    sink.append(source);
                    sink.sleep_until_end(); // Keeps background thread alive until sound finishes
                }
            }
        }
    });
}

fn switch_to_device_and_notify(
    app_handle: &tauri::AppHandle,
    device_name: String,
) -> Result<(), String> {
    switch_to_device(device_name.clone())?;
    log::info!("Switched audio output to {device_name}");

    let active_device = app_handle
        .try_state::<ActiveDeviceState>()
        .ok_or_else(|| "Active device state is unavailable.".to_string())?;
    *active_device
        .0
        .lock()
        .map_err(|_| "Could not update the active device.".to_string())? = device_name.clone();

    if let Some(tray) = app_handle.tray_by_id("main_tray") {
        if let Some(icons) = app_handle.try_state::<AppIcons>() {
            if let Err(error) = update_tray_icon_by_name(
                &tray,
                &device_name,
                &icons,
                configured_tray_icon_color(app_handle),
            ) {
                log::error!("{error}");
            }
        }
    }

    app_handle
        .emit("device-switched-externally", device_name)
        .map_err(|error| format!("Device switched, but the UI could not be updated: {error}"))?;
    play_confirmation_sound();
    Ok(())
}

fn cycle_to_next_device(app_handle: &tauri::AppHandle) -> Result<(), String> {
    let all_devices = get_audio_devices()?;
    let valid_devices = app_handle
        .try_state::<ValidDevicesState>()
        .ok_or_else(|| "Device selection state is unavailable.".to_string())?
        .devices
        .lock()
        .map_err(|_| "Could not access device selection.".to_string())?
        .clone();
    let allowed_devices = all_devices
        .into_iter()
        .filter(|device| valid_devices.contains(device))
        .collect::<Vec<_>>();

    if allowed_devices.is_empty() {
        return Err("No devices are enabled for cycling.".to_string());
    }

    let current_device = get_current_device()?;
    let current_index = allowed_devices
        .iter()
        .position(|device| device == &current_device)
        .unwrap_or(allowed_devices.len() - 1);
    let next_device = allowed_devices[(current_index + 1) % allowed_devices.len()].clone();
    switch_to_device_and_notify(app_handle, next_device)
}

fn on_global_shortcut(app_handle: &tauri::AppHandle, shortcut: &Shortcut) {
    let Some(state) = app_handle.try_state::<HotkeyRuntimeState>() else {
        return;
    };
    let configuration = state
        .data
        .lock()
        .ok()
        .and_then(|data| data.actions.get(&shortcut.id()).cloned());
    let Some(configuration) = configuration else {
        return;
    };

    log::info!("Global hotkey activated: {}", configuration.macro_keys);
    let app_handle = app_handle.clone();
    std::thread::spawn(move || {
        let result = match configuration.action.as_str() {
            "cycle" => cycle_to_next_device(&app_handle),
            "change_to" => switch_to_device_and_notify(&app_handle, configuration.target),
            _ => Err("Unsupported hotkey action.".to_string()),
        };
        if let Err(error) = result {
            log::error!("Hotkey action failed: {error}");
            let _ = app_handle.emit("hotkey-error", error);
        }
    });
}

// Custom command called by frontend when window switches device to keep tray in sync
#[tauri::command]
fn sync_window_to_tray(app_handle: tauri::AppHandle, device_name: String) {
    if let Some(state) = app_handle.try_state::<ActiveDeviceState>() {
        if let Ok(mut guard) = state.0.lock() {
            *guard = device_name.clone();
        }
    }
    if let Some(tray) = app_handle.tray_by_id("main_tray") {
        if let Some(icons) = app_handle.try_state::<AppIcons>() {
            if let Err(error) = update_tray_icon_by_name(
                &tray,
                &device_name,
                &icons,
                configured_tray_icon_color(&app_handle),
            ) {
                log::error!("{error}");
            }
        }
    }
    play_confirmation_sound();
}

#[tauri::command]
fn hide_window(app_handle: tauri::AppHandle) {
    if let Some(window) = app_handle.get_webview_window("main") {
        let _ = window.hide();
    }
}

#[tauri::command]
fn minimize_window(app_handle: tauri::AppHandle) -> Result<(), String> {
    let window = app_handle
        .get_webview_window("main")
        .ok_or_else(|| "Main window is unavailable".to_string())?;
    window
        .minimize()
        .map_err(|error| format!("Failed to minimize the main window: {error}"))
}

#[tauri::command]
fn get_application_theme(app_handle: tauri::AppHandle) -> Result<Option<String>, String> {
    let preference = app_handle
        .try_state::<AppThemePreference>()
        .ok_or_else(|| "Theme preference is unavailable.".to_string())?;
    preference
        .theme
        .lock()
        .map(|theme| theme.map(|theme| theme.as_str().to_string()))
        .map_err(|_| "Could not read the theme preference.".to_string())
}

#[tauri::command]
fn set_application_theme(app_handle: tauri::AppHandle, theme: String) -> Result<(), String> {
    let theme = AppTheme::parse(&theme).ok_or_else(|| "Unsupported theme selected.".to_string())?;
    let preference = app_handle
        .try_state::<AppThemePreference>()
        .ok_or_else(|| "Theme preference is unavailable.".to_string())?;
    let mut saved_theme = preference
        .theme
        .lock()
        .map_err(|_| "Could not update the theme preference.".to_string())?;
    let serialized_theme = serde_json::to_vec(&theme)
        .map_err(|error| format!("Could not encode the theme preference: {error}"))?;
    fs::write(&preference.config_path, serialized_theme)
        .map_err(|error| format!("Could not save the theme preference: {error}"))?;
    *saved_theme = Some(theme);
    drop(saved_theme);
    app_handle.set_theme(Some(theme.as_tauri_theme()));
    Ok(())
}

#[tauri::command]
fn get_tray_icon_color(app_handle: tauri::AppHandle) -> Result<String, String> {
    let preference = app_handle
        .try_state::<TrayIconPreference>()
        .ok_or_else(|| "Tray icon preference is unavailable.".to_string())?;
    let color = preference
        .color
        .lock()
        .map_err(|_| "Could not read the tray icon preference.".to_string())?;
    Ok(color.as_str().to_string())
}

#[tauri::command]
fn set_tray_icon_color(
    app_handle: tauri::AppHandle,
    color: String,
) -> Result<String, String> {
    let color = TrayIconColor::parse(&color)
        .ok_or_else(|| "Unsupported tray icon colour selected.".to_string())?;
    let preference = app_handle
        .try_state::<TrayIconPreference>()
        .ok_or_else(|| "Tray icon preference is unavailable.".to_string())?;
    let mut current_color = preference
        .color
        .lock()
        .map_err(|_| "Could not update the tray icon preference.".to_string())?;
    let serialized_color = serde_json::to_vec(color.as_str())
        .map_err(|error| format!("Could not encode the tray icon preference: {error}"))?;
    fs::write(&preference.config_path, serialized_color)
        .map_err(|error| format!("Could not save the tray icon preference: {error}"))?;
    *current_color = color;
    drop(current_color);

    let active_device = app_handle
        .try_state::<ActiveDeviceState>()
        .ok_or_else(|| "Active device state is unavailable.".to_string())?;
    let device_name = active_device
        .0
        .lock()
        .map_err(|_| "Could not read the active audio device.".to_string())?
        .clone();
    if let (Some(tray), Some(icons)) = (
        app_handle.tray_by_id("main_tray"),
        app_handle.try_state::<AppIcons>(),
    ) {
        update_tray_icon_by_name(&tray, &device_name, &icons, color)?;
    }

    log::info!("Tray icon colour preference set to {}", color.as_str());
    Ok(color.as_str().to_string())
}

async fn fetch_latest_github_release() -> Result<GitHubRelease, String> {

    reqwest::Client::new()
        .get(GITHUB_RELEASES_API_URL)
        .header(reqwest::header::USER_AGENT, "Tahono-Tray")
        .send()
        .await
        .map_err(|error| format!("Could not contact GitHub Releases: {error}"))?
        .error_for_status()
        .map_err(|error| format!("GitHub Releases returned an error: {error}"))?
        .json::<GitHubRelease>()
        .await
        .map_err(|error| format!("Could not read the latest GitHub release: {error}"))
}

fn release_is_newer(latest: &str, current: &str) -> Result<bool, String> {
    let latest = semver::Version::parse(latest.trim_start_matches('v'))
        .map_err(|error| format!("Latest release version is invalid: {error}"))?;
    let current = semver::Version::parse(current.trim_start_matches('v'))
        .map_err(|error| format!("Current app version is invalid: {error}"))?;
    Ok(latest > current)
}

fn detect_installed_package(install_dir: &Path) -> InstalledPackageKind {
    // Tauri's NSIS installer always places uninstall.exe next to the main executable
    if install_dir.join("uninstall.exe").exists() {
        return InstalledPackageKind::Nsis;
    }

    // For MSI installs, check if the app lives in the user's AppData\Local folder
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        let local_root = Path::new(&local_app_data);
        if install_dir.starts_with(local_root) {
            return InstalledPackageKind::MsiPerUser;
        }
    }

    InstalledPackageKind::MsiPerMachine
}

fn windows_installer_asset(
    release: &GitHubRelease,
    kind: InstalledPackageKind,
) -> Result<&GitHubReleaseAsset, String> {
    let preferred_ext = match kind {
        InstalledPackageKind::Nsis => ".exe",
        InstalledPackageKind::MsiPerUser | InstalledPackageKind::MsiPerMachine => ".msi",
    };

    release
        .assets
        .iter()
        .find(|asset| asset.name.to_ascii_lowercase().ends_with(preferred_ext))
        .ok_or_else(|| {
            format!("The latest release has no matching ({preferred_ext}) Windows installer asset.")
        })
}

fn update_installer_command(
    installer_path: &Path,
    install_dir: &Path,
    log_path: &Path,
    kind: InstalledPackageKind,
) -> Result<Command, String> {
    let extension = installer_path
        .extension()
        .and_then(|extension| extension.to_str())
        .ok_or_else(|| "The downloaded update has no installer file extension.".to_string())?;

    let clean_dir = install_dir.to_string_lossy();
    let trimmed_dir = clean_dir.trim_end_matches(&['\\', '/'][..]);

    if extension.eq_ignore_ascii_case("msi") {
        let mut command = Command::new("msiexec.exe");
        command.arg("/i").arg(installer_path);

        let mut install_dir_raw = OsString::from("INSTALLDIR=\"");
        install_dir_raw.push(trimmed_dir);
        install_dir_raw.push("\"");
        command.raw_arg(install_dir_raw);

        if kind == InstalledPackageKind::MsiPerUser {
            command.arg("ALLUSERS=2").arg("MSIINSTALLPERUSER=1");
        }

        command
            .arg("/passive")
            .arg("/norestart")
            .arg("/log")
            .arg(log_path);

        Ok(command)
    } else if extension.eq_ignore_ascii_case("exe") {
        // NSIS silent update: /S is case-sensitive, and /D= must be the last argument and unquoted
        let mut command = Command::new(installer_path);
        let mut dir_arg = OsString::from("/D=");
        dir_arg.push(trimmed_dir);

        command.arg("/S").raw_arg(dir_arg);
        Ok(command)
    } else {
        Err("The downloaded update is not a supported Windows installer.".to_string())
    }
}

fn report_update_install_error(app_handle: &tauri::AppHandle, message: String) {
    log::error!("{message}");
    if let Err(error) = app_handle.emit("update-install-failed", message) {
        log::error!("Could not report update installation failure: {error}");
    }
}

fn installed_app_paths() -> Result<(std::path::PathBuf, std::path::PathBuf), String> {
    let executable_path = std::env::current_exe()
        .map_err(|error| format!("Could not locate the running application: {error}"))?;
    let install_dir = executable_path
        .parent()
        .ok_or_else(|| "Could not locate the application installation directory.".to_string())?
        .to_path_buf();
    Ok((executable_path, install_dir))
}

#[tauri::command]
async fn check_for_updates(app_handle: tauri::AppHandle) -> Result<Option<String>, String> {
    let release = fetch_latest_github_release().await?;
    let current_version = app_handle.package_info().version.to_string();
    if !release_is_newer(&release.tag_name, &current_version)? {
        return Ok(None);
    }

    let (_, install_dir) = installed_app_paths()?;
    let package_kind = detect_installed_package(&install_dir);
    windows_installer_asset(&release, package_kind)?;

    Ok(Some(release.tag_name))
}

#[tauri::command]
async fn download_update(app_handle: tauri::AppHandle) -> Result<String, String> {
    let release = fetch_latest_github_release().await?;
    let current_version = app_handle.package_info().version.to_string();
    if !release_is_newer(&release.tag_name, &current_version)? {
        return Err("There is no newer version to download.".to_string());
    }

    let (executable_path, install_dir) = installed_app_paths()?;
    let package_kind = detect_installed_package(&install_dir);
    let asset = windows_installer_asset(&release, package_kind)?;

    if !asset.browser_download_url.starts_with("https://github.com/") {
        return Err("The release installer URL is not a trusted GitHub URL.".to_string());
    }

    let bytes = reqwest::Client::new()
        .get(&asset.browser_download_url)
        .header(reqwest::header::USER_AGENT, "Tahono-Tray")
        .send()
        .await
        .map_err(|error| format!("Could not download the update: {error}"))?
        .error_for_status()
        .map_err(|error| format!("GitHub returned an error while downloading: {error}"))?
        .bytes()
        .await
        .map_err(|error| format!("Could not read the downloaded update: {error}"))?;

    let file_name = std::path::Path::new(&asset.name)
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty() && *name != "." && *name != "..")
        .ok_or_else(|| "The release installer has an invalid filename.".to_string())?;
    let update_dir = app_handle
        .path()
        .app_cache_dir()
        .map_err(|error| format!("Could not access the app cache directory: {error}"))?
        .join("updates");
    fs::create_dir_all(&update_dir)
        .map_err(|error| format!("Could not create the update download directory: {error}"))?;
    let update_path = update_dir.join(file_name);
    fs::write(&update_path, bytes)
        .map_err(|error| format!("Could not save the downloaded update: {error}"))?;

    let install_log_path = update_dir.join("install.log");
    let mut installer = update_installer_command(
        &update_path,
        &install_dir,
        &install_log_path,
        package_kind,
    )?;
    let mut child = installer
        .spawn()
        .map_err(|error| format!("Could not launch the update installer: {error}"))?;
    log::info!(
        "Launched update installer for {} from {}",
        release.tag_name,
        update_path.display()
    );

        let exe_name = executable_path
        .file_name()
        .map(|n| n.to_os_string())
        .unwrap_or_else(|| OsString::from("tahono_tray.exe"));
    let relaunch_path = install_dir.join(exe_name);

    let app_handle_for_monitor = app_handle.clone();
    std::thread::spawn(move || {
        let status = match child.wait() {
            Ok(status) => status,
            Err(error) => {
                report_update_install_error(
                    &app_handle_for_monitor,
                    format!("Could not wait for the update installer: {error}"),
                );
                return;
            }
        };
        if !status.success() && status.code() != Some(3010) {
            report_update_install_error(
                &app_handle_for_monitor,
                format!(
                    "The update installer failed with exit code {:?}. See {}.",
                    status.code(),
                    install_log_path.display()
                ),
            );
            return;
        }

        // Spawn the newly installed binary directly in its own detached job/process group
        let mut relaunch = std::process::Command::new(&relaunch_path);
        relaunch
            .current_dir(&install_dir)
            .creation_flags(0x00000008 | 0x01000000); // DETACHED_PROCESS | CREATE_BREAKAWAY_FROM_JOB

        if let Err(error) = relaunch.spawn() {
            report_update_install_error(
                &app_handle_for_monitor,
                format!(
                    "The update installed, but could not launch {}: {error}",
                    relaunch_path.display()
                ),
            );
            return;
        }

        app_handle_for_monitor.exit(0);
    });

    Ok(update_path.to_string_lossy().into_owned())
}

#[tauri::command]
fn get_app_version(app_handle: tauri::AppHandle) -> String {
    app_handle.package_info().version.to_string()
}

fn main() {
  let app_log_state = AppLogState::default();
  let app_log_target = app_log_state.target();
  tauri::Builder::default()
    .plugin(
        tauri_plugin_log::Builder::new()
            .clear_targets()
            .target(Target::new(TargetKind::Stdout))
            .target(app_log_target)
            .level(log::LevelFilter::Info)
            .filter(|metadata| {
                matches!(metadata.level(), log::Level::Info | log::Level::Error)
            })
            .build(),
    )
    .plugin(
        tauri_plugin_global_shortcut::Builder::new()
            .with_handler(|app_handle, shortcut, event| {
                if event.state == ShortcutState::Pressed {
                    on_global_shortcut(app_handle, shortcut);
                }
            })
            .build(),
    )
    .invoke_handler(tauri::generate_handler![
        get_audio_devices,
        get_current_device,
        switch_to_device,
        get_valid_devices,
        set_valid_devices,
        get_device_types,
        set_device_type,
        get_run_on_startup,
        set_run_on_startup,
        get_application_theme,
        sync_window_to_tray, // Registered tracking link
        hide_window,
        minimize_window,
        set_application_theme,
        get_tray_icon_color,
        set_tray_icon_color,
        get_app_version,
        check_for_updates,
        download_update,
        get_hotkey_configurations,
        set_hotkey_configurations,
        activate_saved_hotkeys,
        get_app_log_mode,
        set_app_log_mode,
        write_app_log,
    ])
    .setup(move |app| {
      let app_log_state = app_log_state.clone();
      let available_devices = get_audio_devices()
          .map_err(|error| std::io::Error::new(std::io::ErrorKind::Other, error))?;
      let config_dir = app.path().app_config_dir()?;
      fs::create_dir_all(&config_dir)?;
      let executable_directory = std::env::current_exe()?
          .parent()
          .ok_or_else(|| std::io::Error::other("Could not resolve the application directory."))?
          .to_path_buf();
      if let Err(error) = app_log_state.initialize(
          executable_directory,
          config_dir.join("debug-logging.json"),
      ) {
          log::error!("Could not initialize app logging: {error}");
      }
      app.manage(app_log_state);
      let config_path = config_dir.join("valid-devices.json");
      let device_types_config_path = config_dir.join("device-types.json");
      let theme_config_path = config_dir.join("theme.json");
      let hotkeys_config_path = config_dir.join("hotkeys.json");
      let tray_icon_color_path = config_dir.join("tray-icon-color.json");
      let saved_theme = match fs::read(&theme_config_path) {
          Ok(config) => match serde_json::from_slice::<AppTheme>(&config) {
              Ok(theme) => Some(theme),
              Err(error) => {
                  log::error!("Could not parse saved theme preference: {error}");
                  None
              }
          },
          Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
          Err(error) => {
              log::error!("Could not load saved theme preference: {error}");
              None
          }
      };
      app.manage(AppThemePreference {
          theme: Mutex::new(saved_theme),
          config_path: theme_config_path,
      });
      app.handle()
          .set_theme(Some(saved_theme.unwrap_or(AppTheme::Dark).as_tauri_theme()));
      let tray_icon_color = match fs::read_to_string(&tray_icon_color_path) {
          Ok(value) => match serde_json::from_str::<String>(&value) {
              Ok(value) => match TrayIconColor::parse(&value) {
                  Some(color) => color,
                  None => {
                      log::error!("Saved tray icon colour preference is invalid; using Auto");
                      TrayIconColor::Auto
                  }
              },
              Err(error) => {
                  log::error!("Could not parse tray icon colour preference: {error}");
                  TrayIconColor::Auto
              }
          },
          Err(error) if error.kind() == std::io::ErrorKind::NotFound => TrayIconColor::Auto,
          Err(error) => {
              log::error!("Could not load tray icon colour preference: {error}");
              TrayIconColor::Auto
          }
      };
      app.manage(TrayIconPreference {
          color: Mutex::new(tray_icon_color),
          config_path: tray_icon_color_path,
      });
      let selected_devices = if config_path.exists() {
          let config = fs::read(&config_path)?;
          let stored_devices: Vec<String> = serde_json::from_slice(&config)?;
          stored_devices
              .into_iter()
              .filter(|device| available_devices.contains(device))
              .collect()
      } else {
          available_devices
      };
      app.manage(ValidDevicesState {
          devices: Mutex::new(selected_devices),
          config_path,
      });
      let device_types = if device_types_config_path.exists() {
          let config = fs::read(&device_types_config_path)?;
          serde_json::from_slice::<HashMap<String, DeviceType>>(&config)?
      } else {
          HashMap::new()
      };
      app.manage(DeviceTypesState {
          device_types: Mutex::new(device_types),
          config_path: device_types_config_path,
      });

      let saved_hotkeys = if hotkeys_config_path.exists() {
          let config = fs::read(&hotkeys_config_path)?;
          serde_json::from_slice::<Vec<HotkeyConfiguration>>(&config)?
      } else {
          Vec::new()
      };
      let (_, actions) = prepare_hotkeys(&saved_hotkeys)
          .map_err(|error| std::io::Error::other(error))?;
      app.manage(HotkeyRuntimeState {
          config_path: hotkeys_config_path,
          update_lock: Mutex::new(()),
          data: Mutex::new(HotkeyRuntimeData {
              configurations: saved_hotkeys,
              actions,
          }),
      });

      let icons = AppIcons {
          headphones_black: Image::from_bytes(include_bytes!("../resources/swap-headphone-black-200px.png"))
              .expect("Failed to load black headphones icon"),
          headphones_white: Image::from_bytes(include_bytes!("../resources/swap-headphone-white-200px.png"))
              .expect("Failed to load white headphones icon"),
          speaker_black: Image::from_bytes(include_bytes!("../resources/swap-speaker-black-200px.png"))
              .expect("Failed to load black speaker icon"),
          speaker_white: Image::from_bytes(include_bytes!("../resources/swap-speaker-white-200px.png"))
              .expect("Failed to load white speaker icon"),
      };

      let initial_device = get_current_device().unwrap_or_default();

      app.manage(icons.clone());
      app.manage(ActiveDeviceState(Mutex::new(initial_device.clone())));

      let hide = MenuItemBuilder::new("Hide").id("hide").build(app).unwrap();
      let show = MenuItemBuilder::new("Show").id("show").build(app).unwrap();
      let quit = MenuItemBuilder::new("Quit").id("quit").build(app).unwrap();
      let menu = MenuBuilder::new(app)
        .items(&[&hide, &show])
        .separator()
        .item(&quit)
        .build()
        .unwrap();

      let tray = TrayIconBuilder::with_id("main_tray") 
        .icon(app.default_window_icon().unwrap().clone())
        .tooltip("Tahono Tray")
        .menu(&menu)
        .on_menu_event(|app, event| match event.id().as_ref() {
          "hide" => { let _ = app.get_webview_window("main").unwrap().hide(); }
          "show" => { let _ = app.get_webview_window("main").unwrap().show(); }
          "quit" => {
            log::info!("User command: quit Tahono Tray");
            app.exit(0);
          }
          _ => {}
        })
        .show_menu_on_left_click(false)
        .on_tray_icon_event(move |_tray, event| match event {
          TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } => {
            if let Err(error) = cycle_to_next_device(_tray.app_handle()) {
                log::error!("Could not cycle audio devices: {error}");
            }
          }
          _ => {}
        })
        .build(app)
        .unwrap();

      if let Err(error) = update_tray_icon_by_name(
          &tray,
          &initial_device,
          &icons,
          tray_icon_color,
      ) {
          log::error!("{error}");
      }

      log::info!("Tahono Tray started");
      Ok(())
    })
    .run(tauri::generate_context!())
    .expect("error while running tauri application");
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
