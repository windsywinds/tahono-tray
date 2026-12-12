use super::invoke_command;
use super::Theme;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::spawn_local;
use web_sys::{Event, HtmlSelectElement};
use yew::prelude::*;

#[derive(Properties, PartialEq)]
pub struct SettingsProps {
    pub theme: Theme,
    pub theme_loaded: bool,
    pub on_theme_change: Callback<Theme>,
}

#[function_component(Settings)]
pub fn settings(props: &SettingsProps) -> Html {
    let run_on_startup = use_state(|| None::<bool>);
    let saving = use_state(|| false);
    let tray_icon_color = use_state(|| None::<String>);
    let saving_tray_icon_color = use_state(|| false);
    let error_message = use_state(String::new);

    {
        let run_on_startup = run_on_startup.clone();
        let error_message = error_message.clone();
        use_effect_with((), move |_| {
            spawn_local(async move {
                match invoke_command("get_run_on_startup", JsValue::NULL).await {
                    Ok(result) => match serde_wasm_bindgen::from_value::<bool>(result) {
                        Ok(enabled) => run_on_startup.set(Some(enabled)),
                        Err(_) => {
                            super::report_error(&error_message, "Could not load startup setting.")
                        }
                    },
                    Err(_) => {
                        super::report_error(&error_message, "Could not load startup setting.")
                    }
                }
            });
            || {}
        });
    }

    {
        let tray_icon_color = tray_icon_color.clone();
        let error_message = error_message.clone();
        use_effect_with((), move |_| {
            spawn_local(async move {
                match invoke_command("get_tray_icon_color", JsValue::NULL).await {
                    Ok(result) => match serde_wasm_bindgen::from_value::<String>(result) {
                        Ok(color) => tray_icon_color.set(Some(color)),
                        Err(_) => super::report_error(
                            &error_message,
                            "Could not load the tray icon colour preference.",
                        ),
                    },
                    Err(error) => super::report_error(
                        &error_message,
                        error.as_string().unwrap_or_else(|| {
                            "Could not load the tray icon colour preference.".to_string()
                        }),
                    ),
                }
            });
            || {}
        });
    }

    let on_run_on_startup_change = {
        let run_on_startup = run_on_startup.clone();
        let saving = saving.clone();
        let error_message = error_message.clone();
        Callback::from(move |event: Event| {
            let input: web_sys::HtmlInputElement = event.target_unchecked_into();
            let enabled = input.checked();
            let run_on_startup = run_on_startup.clone();
            let saving = saving.clone();
            let error_message = error_message.clone();
            saving.set(true);
            spawn_local(async move {
                let args = serde_wasm_bindgen::to_value(&serde_json::json!({
                    "enabled": enabled
                }))
                .unwrap();
                match invoke_command("set_run_on_startup", args).await {
                    Ok(_) => {
                        run_on_startup.set(Some(enabled));
                        super::logger::Logger::info(format!(
                            "Launch on Windows startup {}.",
                            if enabled { "enabled" } else { "disabled" }
                        ));
                        error_message.set(String::new());
                    }
                    Err(error) => super::report_error(
                        &error_message,
                        error
                            .as_string()
                            .unwrap_or_else(|| "Could not update startup setting.".to_string()),
                    ),
                }
                saving.set(false);
            });
        })
    };

    let on_theme_change = {
        let on_theme_change = props.on_theme_change.clone();
        let error_message = error_message.clone();
        Callback::from(move |event: Event| {
            let select: HtmlSelectElement = event.target_unchecked_into();
            if let Some(theme) = Theme::parse(&select.value()) {
                on_theme_change.emit(theme);
                error_message.set(String::new());
            } else {
                super::report_error(&error_message, "Unsupported theme selected.");
            }
        })
    };

    let on_tray_icon_color_change = {
        let tray_icon_color = tray_icon_color.clone();
        let saving_tray_icon_color = saving_tray_icon_color.clone();
        let error_message = error_message.clone();
        Callback::from(move |event: Event| {
            let select: HtmlSelectElement = event.target_unchecked_into();
            let color = select.value();
            let tray_icon_color = tray_icon_color.clone();
            let saving_tray_icon_color = saving_tray_icon_color.clone();
            let error_message = error_message.clone();
            saving_tray_icon_color.set(true);
            spawn_local(async move {
                let args = serde_wasm_bindgen::to_value(&serde_json::json!({
                    "color": color
                }))
                .unwrap();
                match invoke_command("set_tray_icon_color", args).await {
                    Ok(result) => match serde_wasm_bindgen::from_value::<String>(result) {
                        Ok(saved_color) => {
                            tray_icon_color.set(Some(saved_color));
                            error_message.set(String::new());
                        }
                        Err(_) => super::report_error(
                            &error_message,
                            "Could not confirm the saved tray icon colour.",
                        ),
                    },
                    Err(error) => super::report_error(
                        &error_message,
                        error.as_string().unwrap_or_else(|| {
                            "Could not save the tray icon colour preference.".to_string()
                        }),
                    ),
                }
                saving_tray_icon_color.set(false);
            });
        })
    };

    html! {
        <>
            <h1 class="text-2xl font-bold text-left">{"Settings"}</h1>
            <div class="settings-list mt-4 flex w-full flex-col gap-4">
                <section class="item-card">
                    <label class="flex flex-row items-center justify-between w-full cursor-pointer">
                        <span>{"Launch on windows startup"}</span>
                        <input
                            type="checkbox"
                            role="switch"
                            class="toggle"
                            checked={(*run_on_startup).unwrap_or(false)}
                            disabled={run_on_startup.is_none() || *saving}
                            onchange={on_run_on_startup_change}
                        />
                    </label>
                </section>
                <section class="item-card">
                    <label class="flex flex-row items-center justify-between w-full">
                        <span>{"Theme"}</span>
                        <select
                            class="theme-select"
                            disabled={!props.theme_loaded}
                            onchange={on_theme_change}>
                            <option value="dark" selected={props.theme == Theme::Dark}>{"Dark"}</option>
                            <option value="light" selected={props.theme == Theme::Light}>{"Light"}</option>
                        </select>
                    </label>
                </section>
                <section class="item-card">
                    <label class="flex flex-row items-center justify-between w-full">
                        <span>{"Tray icon colour"}</span>
                        <select
                            class="theme-select"
                            value={tray_icon_color.as_deref().unwrap_or("auto").to_string()}
                            disabled={tray_icon_color.is_none() || *saving_tray_icon_color}
                            onchange={on_tray_icon_color_change}>
                            <option value="auto">{"Auto"}</option>
                            <option value="black">{"Black"}</option>
                            <option value="white">{"White"}</option>
                        </select>
                    </label>
                </section>
            </div>
            if !error_message.is_empty() {
                <p class="theme-error mt-2">{(*error_message).clone()}</p>
            }
        </>
    }
}
