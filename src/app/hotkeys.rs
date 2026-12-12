use super::invoke_command;
use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::spawn_local;
use web_sys::{Event, FocusEvent, HtmlSelectElement, KeyboardEvent, MouseEvent};
use yew::prelude::*;

const HOTKEYS_STORAGE_KEY: &str = "Tahono Tray.hotkeys";

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct HotkeyConfig {
    #[serde(default)]
    id: String,
    macro_keys: String,
    action: String,
    target: String,
}

impl Default for HotkeyConfig {
    fn default() -> Self {
        Self {
            id: String::new(),
            macro_keys: String::new(),
            action: "cycle".to_string(),
            target: String::new(),
        }
    }
}

fn new_hotkey_id() -> String {
    format!("{}-{}", js_sys::Date::now(), js_sys::Math::random())
}

fn load_hotkeys() -> Result<Vec<HotkeyConfig>, String> {
    let window = web_sys::window().ok_or_else(|| "Could not access the app window.".to_string())?;
    let storage = window
        .local_storage()
        .map_err(|_| "Could not access saved hotkey configurations.".to_string())?
        .ok_or_else(|| "Hotkey configuration storage is unavailable.".to_string())?;
    let saved = storage
        .get_item(HOTKEYS_STORAGE_KEY)
        .map_err(|_| "Could not load saved hotkey configurations.".to_string())?;

    match saved {
        Some(value) => {
            let mut hotkeys: Vec<HotkeyConfig> = serde_json::from_str(&value)
                .map_err(|_| "Saved hotkey configurations are invalid.".to_string())?;
            for hotkey in &mut hotkeys {
                if hotkey.id.is_empty() {
                    hotkey.id = new_hotkey_id();
                }
            }
            Ok(hotkeys)
        }
        None => Ok(Vec::new()),
    }
}

fn clear_migrated_hotkeys() -> Result<(), String> {
    let window = web_sys::window().ok_or_else(|| "Could not access the app window.".to_string())?;
    let storage = window
        .local_storage()
        .map_err(|_| "Could not access saved hotkey configurations.".to_string())?
        .ok_or_else(|| "Hotkey configuration storage is unavailable.".to_string())?;
    storage
        .remove_item(HOTKEYS_STORAGE_KEY)
        .map_err(|_| "Could not clear migrated hotkey configurations.".to_string())
}

#[derive(Properties, PartialEq)]
struct HotkeyEntryProps {
    config: HotkeyConfig,
    devices: Vec<String>,
    index: Option<usize>,
    saving: bool,
    on_save: Callback<(Option<usize>, HotkeyConfig)>,
    on_delete: Callback<Option<usize>>,
}

#[function_component(HotkeyEntry)]
fn hotkey_entry(props: &HotkeyEntryProps) -> Html {
    let macro_keys = use_state(|| props.config.macro_keys.clone());
    let action = use_state(|| props.config.action.clone());
    let target = use_state(|| props.config.target.clone());
    let listening = use_state(|| false);
    let error_message = use_state(String::new);

    let on_focus = {
        let listening = listening.clone();
        Callback::from(move |_event: FocusEvent| listening.set(true))
    };

    let on_click = {
        let listening = listening.clone();
        Callback::from(move |_event: MouseEvent| listening.set(true))
    };

    let on_key_down = {
        let macro_keys = macro_keys.clone();
        let listening = listening.clone();
        Callback::from(move |event: KeyboardEvent| {
            if !*listening {
                return;
            }

            event.prevent_default();
            event.stop_propagation();
            let key = event.key();
            if matches!(key.as_str(), "Control" | "Alt" | "Shift" | "Meta") {
                return;
            }

            let mut keys = Vec::new();
            if event.ctrl_key() {
                keys.push("Ctrl");
            }
            if event.alt_key() {
                keys.push("Alt");
            }
            if event.shift_key() {
                keys.push("Shift");
            }
            if event.meta_key() {
                keys.push("Meta");
            }
            keys.push(match key.as_str() {
                " " => "Space",
                "Escape" => "Esc",
                "ArrowUp" => "Up",
                "ArrowDown" => "Down",
                "ArrowLeft" => "Left",
                "ArrowRight" => "Right",
                _ => key.as_str(),
            });

            macro_keys.set(keys.join(" + "));
            listening.set(false);
        })
    };

    let on_action_change = {
        let action = action.clone();
        Callback::from(move |event: Event| {
            let select: HtmlSelectElement = event.target_unchecked_into();
            action.set(select.value());
        })
    };

    let on_target_change = {
        let target = target.clone();
        Callback::from(move |event: Event| {
            let select: HtmlSelectElement = event.target_unchecked_into();
            target.set(select.value());
        })
    };

    let on_save_click = {
        let macro_keys = macro_keys.clone();
        let action = action.clone();
        let target = target.clone();
        let devices = props.devices.clone();
        let error_message = error_message.clone();
        let on_save = props.on_save.clone();
        let index = props.index;
        let id = props.config.id.clone();
        Callback::from(move |_event: MouseEvent| {
            if macro_keys.trim().is_empty() {
                error_message
                    .set("Select the macro input and press a key combination.".to_string());
                return;
            }
            if *action == "change_to"
                && !devices
                    .iter()
                    .any(|device| device.as_str() == target.as_str())
            {
                error_message.set("Choose an available target device.".to_string());
                return;
            }

            error_message.set(String::new());
            on_save.emit((
                index,
                HotkeyConfig {
                    id: id.clone(),
                    macro_keys: (*macro_keys).clone(),
                    action: (*action).clone(),
                    target: (*target).clone(),
                },
            ));
        })
    };

    let on_delete_click = {
        let on_delete = props.on_delete.clone();
        let index = props.index;
        Callback::from(move |_event: MouseEvent| on_delete.emit(index))
    };

    html! {
        <>
            <div class="hotkey-entry-fields flex flex-col gap-4">
                <label class="flex flex-col gap-2">
                    <span>{"Macro input"}</span>
                    <input
                        type="text"
                        class="hotkey-key-input theme-control"
                        readonly=true
                        value={(*macro_keys).clone()}
                        placeholder={if *listening { "Press a key combination..." } else { "Click here, then press a key combination" }}
                        onfocus={on_focus}
                        onclick={on_click}
                        onkeydown={on_key_down}
                    />
                    <span class="hotkey-help">
                        {if *listening { "Listening for keys" } else { "Select the field to record a shortcut" }}
                    </span>
                </label>

                <div class="flex flex-row gap-4">
                <label class="flex flex-col gap-2">
                    <span>{"Action"}</span>
                    <select class="theme-select" onchange={on_action_change}>
                        <option value="cycle" selected={*action == "cycle"}>{"Cycle devices"}</option>
                        <option value="change_to" selected={*action == "change_to"}>{"Change to"}</option>
                    </select>
                </label>

                if *action == "change_to" {
                    <label class="flex flex-col gap-2">
                        <span>{"Target device"}</span>
                        <select
                            class="theme-select"
                            disabled={props.devices.is_empty()}
                            onchange={on_target_change}>
                            <option value="" selected={target.is_empty()}>
                                {if props.devices.is_empty() { "No audio devices available" } else { "Choose a device" }}
                            </option>
                            {for props.devices.iter().map(|device| html! {
                                <option value={device.clone()} selected={*target == *device}>{device}</option>
                            })}
                        </select>
                    </label>
                }
                </div>

                if !error_message.is_empty() {
                    <p class="theme-error">{(*error_message).clone()}</p>
                }

                <div class="flex flex-row gap-2">
                    <button
                        type="button"
                        class="theme-control py-2 px-3 rounded-lg"
                        disabled={props.saving}
                        onclick={on_save_click}>
                        {"Save"}
                    </button>
                    <button
                        type="button"
                        class="theme-control py-2 px-3 rounded-lg"
                        disabled={props.saving}
                        onclick={on_delete_click}>
                        {"Delete"}
                    </button>
                </div>
            </div>
        </>
    }
}

#[function_component(Hotkeys)]
pub fn hotkeys() -> Html {
    let hotkeys = use_state(Vec::<HotkeyConfig>::new);
    let devices = use_state(Vec::<String>::new);
    let show_new = use_state(|| false);
    let error_message = use_state(String::new);
    let saving = use_state(|| false);

    {
        let hotkeys = hotkeys.clone();
        let devices = devices.clone();
        let error_message = error_message.clone();
        use_effect_with((), move |_| {
            spawn_local(async move {
                match invoke_command("get_hotkey_configurations", JsValue::NULL).await {
                    Ok(result) => match serde_wasm_bindgen::from_value::<Vec<HotkeyConfig>>(result)
                    {
                        Ok(mut saved_hotkeys) => {
                            if saved_hotkeys.is_empty() {
                                match load_hotkeys() {
                                    Ok(legacy_hotkeys) if !legacy_hotkeys.is_empty() => {
                                        let args =
                                            serde_wasm_bindgen::to_value(&serde_json::json!({
                                                "configurations": legacy_hotkeys
                                            }))
                                            .unwrap();
                                        match invoke_command("set_hotkey_configurations", args)
                                            .await
                                        {
                                            Ok(_) => {
                                                if let Err(message) = clear_migrated_hotkeys() {
                                                    super::report_error(&error_message, message);
                                                }
                                                saved_hotkeys = legacy_hotkeys;
                                            }
                                            Err(error) => super::report_error(
                                                &error_message,
                                                error.as_string().unwrap_or_else(|| {
                                                    "Could not activate saved hotkeys.".to_string()
                                                }),
                                            ),
                                        }
                                    }
                                    Ok(_) => {}
                                    Err(message) => {
                                        super::report_error(&error_message, message)
                                    }
                                }
                            } else if let Err(message) = clear_migrated_hotkeys() {
                                super::report_error(&error_message, message);
                            }
                            hotkeys.set(saved_hotkeys);
                        }
                        Err(_) => super::report_error(
                            &error_message,
                            "Could not load saved hotkey configurations.",
                        ),
                    },
                    Err(error) => super::report_error(
                        &error_message,
                        error.as_string().unwrap_or_else(|| {
                            "Could not load saved hotkey configurations.".to_string()
                        }),
                    ),
                }

                match invoke_command("get_valid_devices", JsValue::NULL).await {
                    Ok(result) => match serde_wasm_bindgen::from_value::<Vec<String>>(result) {
                        Ok(selected_devices) => devices.set(selected_devices),
                        Err(_) => super::report_error(
                            &error_message,
                            "Could not load selected devices.",
                        ),
                    },
                    Err(_) => {
                        super::report_error(&error_message, "Could not load selected devices.")
                    }
                }
            });
            || {}
        });
    }

    let on_save =
        {
            let hotkeys = hotkeys.clone();
            let show_new = show_new.clone();
            let error_message = error_message.clone();
            let saving = saving.clone();
            Callback::from(move |(index, config): (Option<usize>, HotkeyConfig)| {
                let mut updated = (*hotkeys).clone();
                match index {
                    Some(index) if index < updated.len() => updated[index] = config,
                    Some(_) => {
                        super::report_error(
                            &error_message,
                            "Could not find the hotkey configuration to update.",
                        );
                        return;
                    }
                    None => {
                        let mut config = config;
                        config.id = new_hotkey_id();
                        updated.push(config);
                    }
                }

                let args = serde_wasm_bindgen::to_value(&serde_json::json!({
                    "configurations": updated
                }))
                .unwrap();
                let hotkeys = hotkeys.clone();
                let show_new = show_new.clone();
                let error_message = error_message.clone();
                let saving = saving.clone();
                saving.set(true);
                spawn_local(async move {
                    match invoke_command("set_hotkey_configurations", args).await {
                        Ok(_) => {
                            hotkeys.set(updated);
                            if index.is_none() {
                                show_new.set(false);
                            }
                            error_message.set(String::new());
                        }
                        Err(error) => super::report_error(
                            &error_message,
                            error.as_string().unwrap_or_else(|| {
                                "Could not save hotkey configurations.".to_string()
                            }),
                        ),
                    }
                    saving.set(false);
                });
            })
        };

    let on_delete = {
        let hotkeys = hotkeys.clone();
        let show_new = show_new.clone();
        let error_message = error_message.clone();
        let saving = saving.clone();
        Callback::from(move |index: Option<usize>| {
            let Some(index) = index else {
                show_new.set(false);
                return;
            };
            let mut updated = (*hotkeys).clone();
            if index >= updated.len() {
                super::report_error(
                    &error_message,
                    "Could not find the hotkey configuration to delete.",
                );
                return;
            }
            updated.remove(index);

            let args = serde_wasm_bindgen::to_value(&serde_json::json!({
                "configurations": updated
            }))
            .unwrap();
            let hotkeys = hotkeys.clone();
            let error_message = error_message.clone();
            let saving = saving.clone();
            saving.set(true);
            spawn_local(async move {
                match invoke_command("set_hotkey_configurations", args).await {
                    Ok(_) => {
                        hotkeys.set(updated);
                        error_message.set(String::new());
                    }
                    Err(error) => super::report_error(
                        &error_message,
                        error.as_string().unwrap_or_else(|| {
                            "Could not delete hotkey configuration.".to_string()
                        }),
                    ),
                }
                saving.set(false);
            });
        })
    };

    let on_new_hotkey = {
        let show_new = show_new.clone();
        Callback::from(move |_event: MouseEvent| show_new.set(!*show_new))
    };

    html! {
        <>
            <h1 class="text-2xl font-bold text-left">{"Hotkeys"}</h1>
            <div class="settings-list mt-4 flex flex-col gap-4 text-left">
              <button
                        type="button"
                        class="hotkey-add-button theme-control py-2 px-3 rounded-lg"
                        disabled={*saving}
                        aria-expanded={(*show_new).to_string()}
                        onclick={on_new_hotkey}>
                        {"+ New Hotkey"}
              </button>
            </div>
            <div class="settings-list mt-4 flex w-full flex-col gap-4 text-left">
                if *show_new {    
                  <section class="item-card">
                        <HotkeyEntry
                            config={HotkeyConfig::default()}
                            devices={(*devices).clone()}
                            index={None}
                            saving={*saving}
                            on_save={on_save.clone()}
                            on_delete={on_delete.clone()}
                        />
                  </section>
                }

                {for hotkeys.iter().enumerate().map(|(index, config)| html! {
                    <section key={config.id.clone()} class="item-card">
                        <HotkeyEntry
                            config={config.clone()}
                            devices={(*devices).clone()}
                            index={Some(index)}
                            saving={*saving}
                            on_save={on_save.clone()}
                            on_delete={on_delete.clone()}
                        />
                    </section>
                })}
            </div>
            if !error_message.is_empty() {
                <p class="theme-error mt-2">{(*error_message).clone()}</p>
            }
        </>
    }
}
