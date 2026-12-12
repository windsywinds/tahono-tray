use super::invoke_command;
use super::logger::Logger;
use wasm_bindgen::JsValue;
use wasm_bindgen_futures::spawn_local;
use web_sys::{Event, HtmlInputElement};
use yew::prelude::*;

#[derive(Clone, Copy, PartialEq)]
enum LogMode {
    Off,
    Always,
    Session,
}

impl LogMode {
    fn parse(value: &str) -> Option<Self> {
        match value {
            "off" => Some(Self::Off),
            "always" => Some(Self::Always),
            "session" => Some(Self::Session),
            _ => None,
        }
    }
}

fn report_debug_error(error_message: &UseStateHandle<String>, message: String) {
    Logger::error(message.clone());
    error_message.set(message);
}

fn on_log_mode_change(
    mode: UseStateHandle<LogMode>,
    error_message: UseStateHandle<String>,
    requested_mode: &'static str,
) -> Callback<Event> {
    Callback::from(move |event: Event| {
        let input: HtmlInputElement = event.target_unchecked_into();
        let selected_mode = if input.checked() {
            requested_mode
        } else {
            "off"
        };
        let mode = mode.clone();
        let error_message = error_message.clone();

        spawn_local(async move {
            let args = match serde_wasm_bindgen::to_value(&serde_json::json!({
                "mode": selected_mode
            })) {
                Ok(args) => args,
                Err(error) => {
                    report_debug_error(
                        &error_message,
                        format!("Could not encode the logging preference: {error}"),
                    );
                    return;
                }
            };

            match invoke_command("set_app_log_mode", args).await {
                Ok(result) => match serde_wasm_bindgen::from_value::<String>(result)
                    .ok()
                    .and_then(|value| LogMode::parse(&value))
                {
                    Some(selected) => {
                        mode.set(selected);
                        error_message.set(String::new());
                    }
                    None => report_debug_error(
                        &error_message,
                        "Could not read the selected logging mode.".to_string(),
                    ),
                },
                Err(error) => report_debug_error(
                    &error_message,
                    error
                        .as_string()
                        .unwrap_or_else(|| "Could not update the logging preference.".to_string()),
                ),
            }
        });
    })
}

#[function_component(Debug)]
pub fn debug() -> Html {
    let mode = use_state(|| LogMode::Off);
    let error_message = use_state(String::new);

    {
        let mode = mode.clone();
        let error_message = error_message.clone();
        use_effect_with((), move |_| {
            spawn_local(async move {
                match invoke_command("get_app_log_mode", JsValue::NULL).await {
                    Ok(result) => match serde_wasm_bindgen::from_value::<String>(result)
                        .ok()
                        .and_then(|value| LogMode::parse(&value))
                    {
                        Some(saved_mode) => mode.set(saved_mode),
                        None => report_debug_error(
                            &error_message,
                            "Could not read the saved logging mode.".to_string(),
                        ),
                    },
                    Err(error) => report_debug_error(
                        &error_message,
                        error.as_string().unwrap_or_else(|| {
                            "Could not load the logging preference.".to_string()
                        }),
                    ),
                }
            });
            || {}
        });
    }

    let on_always_change = on_log_mode_change(mode.clone(), error_message.clone(), "always");
    let on_session_change = on_log_mode_change(mode.clone(), error_message.clone(), "session");

    html! {
            <>
            <h1 class="text-2xl font-bold text-left">{"Debug & Testing"}</h1>
            <div class="settings-list mt-4 flex w-full flex-col gap-4 text-left">
              <section class="item-card">
                <label class="flex flex-row items-center justify-between w-full cursor-pointer">
                  <span>{"Always record logs to file"}</span>
                    <input
                      type="checkbox"
                      role="switch"
                      class="toggle"
                      checked={*mode == LogMode::Always}
                      onchange={on_always_change}
                    />
                </label>
              </section>
              <section class="item-card">
                <label class="flex flex-row items-center justify-between w-full cursor-pointer">
                  <span>{"Record logs for current session"}</span>
                    <input
                      type="checkbox"
                      role="switch"
                      class="toggle"
                      checked={*mode == LogMode::Session}
                      onchange={on_session_change}
                    />
                </label>
              </section>
            </div>
            if !error_message.is_empty() {
                <p class="theme-error mt-2">{(*error_message).clone()}</p>
            }
    </>
        }
}
