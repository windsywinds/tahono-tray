use super::invoke_command;
use wasm_bindgen_futures::spawn_local;

pub struct Logger;

impl Logger {
        
    pub fn info(message: impl Into<String>) {
        Self::write("INFO", message.into());
    }

    pub fn error(message: impl Into<String>) {
        Self::write("ERROR", message.into());
    }

    fn write(level: &'static str, message: String) {
        let args = match serde_wasm_bindgen::to_value(&serde_json::json!({
            "level": level,
            "message": message
        })) {
            Ok(args) => args,
            Err(error) => {
                web_sys::console::error_1(
                    &format!("Could not encode a {level} log message: {error}").into(),
                );
                return;
            }
        };

        spawn_local(async move {
            if let Err(error) = invoke_command("write_app_log", args).await {
                web_sys::console::error_1(
                    &format!("Could not write a {level} log message: {error:?}").into(),
                );
            }
        });
    }
}