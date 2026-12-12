use fern::{Dispatch, Output};
use log::Record;
use std::collections::VecDeque;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager};
use tauri_plugin_log::{Target, TargetKind};

pub(crate) const MAX_LOG_LINES: usize = 1000;
const FRONTEND_LOG_TARGET: &str = "tahono_tray::frontend";

#[derive(Clone, Default)]
pub(crate) struct AppLogState(Arc<Mutex<AppLogRuntime>>);

#[derive(Default)]
struct AppLogRuntime {
    mode: AppLogMode,
    log_directory: Option<PathBuf>,
    preference_path: Option<PathBuf>,
}

#[derive(Default)]
enum AppLogMode {
    #[default]
    Disabled,
    Always,
    Session(PathBuf),
}

impl AppLogState {
    pub(crate) fn initialize(
        &self,
        log_directory: PathBuf,
        preference_path: PathBuf,
    ) -> Result<(), String> {
        {
            let mut runtime = self
                .0
                .lock()
                .map_err(|_| "Could not initialize app logging.".to_string())?;
            runtime.log_directory = Some(log_directory);
            runtime.preference_path = Some(preference_path.clone());
            runtime.mode = AppLogMode::Disabled;
        }

        match fs::read(&preference_path) {
            Ok(value) => {
                let enabled: bool = serde_json::from_slice(&value)
                    .map_err(|error| format!("Could not parse app logging preference: {error}"))?;
                if enabled {
                    let mut runtime = self
                        .0
                        .lock()
                        .map_err(|_| "Could not initialize app logging.".to_string())?;
                    runtime.mode = AppLogMode::Always;
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(format!("Could not load app logging preference: {error}"));
            }
        }

        Ok(())
    }

    pub(crate) fn target(&self) -> Target {
        let state = self.clone();
        let dispatch = Dispatch::new().chain(Output::call(move |record| {
            if let Err(error) = state.write_record(record) {
                eprintln!("Could not write app log: {error}");
            }
        }));

        Target::new(TargetKind::Dispatch(dispatch))
    }

    fn write_record(&self, record: &Record<'_>) -> Result<(), String> {
        self.write_line(&record.args().to_string())
    }

    fn write_line(&self, message: &str) -> Result<(), String> {
        let runtime = self
            .0
            .lock()
            .map_err(|_| "Could not access app logging state.".to_string())?;
        let path = match &runtime.mode {
            AppLogMode::Disabled => return Ok(()),
            AppLogMode::Always => runtime
                .log_directory
                .as_ref()
                .map(|directory| directory.join("debug.log")),
            AppLogMode::Session(path) => Some(path.clone()),
        }
        .ok_or_else(|| "App logging has not been initialized.".to_string())?;

        append_bounded_log(&path, message)
            .map_err(|error| format!("Could not write {}: {error}", path.display()))
    }

    fn set_mode(&self, selected_mode: &str) -> Result<String, String> {
        let mut runtime = self
            .0
            .lock()
            .map_err(|_| "Could not update app logging.".to_string())?;
        let log_directory = runtime
            .log_directory
            .as_ref()
            .ok_or_else(|| "App logging has not been initialized.".to_string())?;
        let preference_path = runtime
            .preference_path
            .as_ref()
            .ok_or_else(|| "App logging has not been initialized.".to_string())?;

        let new_mode = match selected_mode {
            "off" => AppLogMode::Disabled,
            "always" => {
                let path = log_directory.join("debug.log");
                OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&path)
                    .map_err(|error| format!("Could not open {}: {error}", path.display()))?;
                trim_log_file(&path)
                    .map_err(|error| format!("Could not trim {}: {error}", path.display()))?;
                AppLogMode::Always
            }
            "session" => AppLogMode::Session(create_session_log_file(log_directory)?),
            _ => return Err("Unsupported app logging mode.".to_string()),
        };
        let always_enabled = matches!(&new_mode, AppLogMode::Always);
        let preference = serde_json::to_vec(&always_enabled)
            .map_err(|error| format!("Could not encode app logging preference: {error}"))?;
        fs::write(preference_path, preference)
            .map_err(|error| format!("Could not save app logging preference: {error}"))?;
        runtime.mode = new_mode;

        Ok(selected_mode.to_string())
    }

    fn write_frontend_log(&self, level: &str, message: &str) -> Result<(), String> {
        match level {
            "INFO" => log::info!(target: FRONTEND_LOG_TARGET, "{message}"),
            "ERROR" => log::error!(target: FRONTEND_LOG_TARGET, "{message}"),
            _ => return Err("Unsupported log level.".to_string()),
        }

        Ok(())
    }
}

pub(crate) fn append_bounded_log(path: &Path, line: &str) -> io::Result<()> {
    let mut lines = read_recent_lines(path)?;
    if lines.len() == MAX_LOG_LINES {
        lines.pop_front();
    }
    lines.push_back(line.replace('\r', "\\r").replace('\n', "\\n"));
    write_lines(path, &lines)
}

fn trim_log_file(path: &Path) -> io::Result<()> {
    let lines = read_recent_lines(path)?;
    write_lines(path, &lines)
}

fn read_recent_lines(path: &Path) -> io::Result<VecDeque<String>> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(VecDeque::new()),
        Err(error) => return Err(error),
    };

    let mut recent_lines = VecDeque::with_capacity(MAX_LOG_LINES);
    for line in BufReader::new(file).lines() {
        let line = line?;
        if recent_lines.len() == MAX_LOG_LINES {
            recent_lines.pop_front();
        }
        recent_lines.push_back(line);
    }
    Ok(recent_lines)
}

fn write_lines(path: &Path, lines: &VecDeque<String>) -> io::Result<()> {
    let file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(path)?;
    let mut writer = BufWriter::new(file);
    for line in lines {
        writeln!(writer, "{line}")?;
    }
    writer.flush()
}

fn create_session_log_file(log_directory: &Path) -> Result<PathBuf, String> {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| format!("Could not create session log timestamp: {error}"))?
        .as_millis();
    let path = log_directory.join(format!("debug-{timestamp}.log"));
    OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&path)
        .map_err(|error| format!("Could not create {}: {error}", path.display()))?;
    Ok(path)
}

#[tauri::command]
pub(crate) fn get_app_log_mode(app_handle: AppHandle) -> Result<String, String> {
    let state = app_handle
        .try_state::<AppLogState>()
        .ok_or_else(|| "App logging state is unavailable.".to_string())?;
    let runtime = state
        .0
        .lock()
        .map_err(|_| "Could not read app logging state.".to_string())?;
    Ok(match &runtime.mode {
        AppLogMode::Disabled => "off",
        AppLogMode::Always => "always",
        AppLogMode::Session(_) => "session",
    }
    .to_string())
}

#[tauri::command]
pub(crate) fn set_app_log_mode(app_handle: AppHandle, mode: String) -> Result<String, String> {
    let state = app_handle
        .try_state::<AppLogState>()
        .ok_or_else(|| "App logging state is unavailable.".to_string())?;
    state.set_mode(&mode)
}

#[tauri::command]
pub(crate) fn write_app_log(
    app_handle: AppHandle,
    level: String,
    message: String,
) -> Result<(), String> {
    let state = app_handle
        .try_state::<AppLogState>()
        .ok_or_else(|| "App logging state is unavailable.".to_string())?;
    state.write_frontend_log(&level, &message)
}
