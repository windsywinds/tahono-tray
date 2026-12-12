use super::invoke_command;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::spawn_local;
use web_sys::{Event, HtmlInputElement, MouseEvent};
use yew::prelude::*;

#[function_component(Devices)]
pub fn devices() -> Html {
    let devices = use_state(Vec::<String>::new);
    let valid_devices = use_state(Vec::<String>::new);
    let current_device = use_state(String::new);
    let error_message = use_state(String::new);
    let saving_selection = use_state(|| false);

    {
        let devices = devices.clone();
        let valid_devices = valid_devices.clone();
        let current_device = current_device.clone();
        let error_message = error_message.clone();
        use_effect_with((), move |_| {
            spawn_local(async move {
                match invoke_command("get_audio_devices", JsValue::NULL).await {
                    Ok(result) => match serde_wasm_bindgen::from_value::<Vec<String>>(result) {
                        Ok(device_list) => devices.set(device_list),
                        Err(_) => {
                            super::report_error(
                                &error_message,
                                "Could not load available devices.",
                            )
                        }
                    },
                    Err(_) => {
                        super::report_error(&error_message, "Could not load available devices.")
                    }
                }

                match invoke_command("get_valid_devices", JsValue::NULL).await {
                    Ok(result) => match serde_wasm_bindgen::from_value::<Vec<String>>(result) {
                        Ok(selected) => valid_devices.set(selected),
                        Err(_) => {
                            super::report_error(
                                &error_message,
                                "Could not load the selected devices.",
                            )
                        }
                    },
                    Err(_) => {
                        super::report_error(&error_message, "Could not load the selected devices.")
                    }
                }

                match invoke_command("get_current_device", JsValue::NULL).await {
                    Ok(result) => match serde_wasm_bindgen::from_value::<String>(result) {
                        Ok(current) => current_device.set(current),
                        Err(_) => {
                            super::report_error(
                                &error_message,
                                "Could not load the current device.",
                            )
                        }
                    },
                    Err(_) => {
                        super::report_error(&error_message, "Could not load the current device.")
                    }
                }
            });
            || {}
        });
    }

    {
        let current_device_ref = use_mut_ref(|| current_device.clone());
        *current_device_ref.borrow_mut() = current_device.clone();

        use_effect_with((), move |_| {
            spawn_local(async move {
                let closure = Closure::<dyn FnMut(JsValue)>::new(move |event_obj: JsValue| {
                    if let Some(payload_val) =
                        js_sys::Reflect::get(&event_obj, &"payload".into()).ok()
                    {
                        if let Ok(raw_device) =
                            serde_wasm_bindgen::from_value::<String>(payload_val)
                        {
                            current_device_ref
                                .borrow()
                                .set(raw_device.trim_matches('"').to_string());
                        }
                    }
                });

                let _unlisten = listen_to_event(
                    "device-switched-externally",
                    closure.as_ref().unchecked_ref(),
                )
                .await;
                closure.forget();
            });
            || {}
        });
    }

    let on_switch_device = {
        let current_device = current_device.clone();
        let error_message = error_message.clone();
        Callback::from(move |device_name: String| {
            let current_device = current_device.clone();
            let error_message = error_message.clone();
            spawn_local(async move {
                let args = serde_wasm_bindgen::to_value(&serde_json::json!({
                    "deviceName": device_name.clone()
                }))
                .unwrap();
                if let Err(error) = invoke_command("switch_to_device", args).await {
                    super::report_error(
                        &error_message,
                        error.as_string().unwrap_or_else(|| {
                            "Could not switch to the selected device.".to_string()
                        }),
                    );
                    return;
                }

                super::logger::Logger::info(format!("Switched audio device to {device_name}."));
                current_device.set(device_name.clone());
                let tray_args = serde_wasm_bindgen::to_value(&serde_json::json!({
                    "deviceName": device_name
                }))
                .unwrap();
                if let Err(error) = invoke_command("sync_window_to_tray", tray_args).await {
                    super::report_error(
                        &error_message,
                        error.as_string().unwrap_or_else(|| {
                            "The device switched, but tray synchronization failed.".to_string()
                        }),
                    );
                } else {
                    error_message.set(String::new());
                }
            });
        })
    };

    let on_device_selection = {
        let valid_devices = valid_devices.clone();
        let error_message = error_message.clone();
        let saving_selection = saving_selection.clone();
        Callback::from(move |(device_name, selected): (String, bool)| {
            if *saving_selection {
                return;
            }
            let mut selected_devices = (*valid_devices).clone();
            if selected {
                if !selected_devices.contains(&device_name) {
                    selected_devices.push(device_name);
                }
            } else {
                selected_devices.retain(|device| device != &device_name);
            }

            let valid_devices = valid_devices.clone();
            let error_message = error_message.clone();
            let saving_selection = saving_selection.clone();
            saving_selection.set(true);
            spawn_local(async move {
                let args = serde_wasm_bindgen::to_value(&serde_json::json!({
                    "deviceNames": selected_devices
                }))
                .unwrap();
                match invoke_command("set_valid_devices", args).await {
                    Ok(result) => match serde_wasm_bindgen::from_value::<Vec<String>>(result) {
                        Ok(selected) => {
                            valid_devices.set(selected);
                            error_message.set(String::new());
                        }
                        Err(_) => super::report_error(
                            &error_message,
                            "Could not save the selected devices.",
                        ),
                    },
                    Err(error) => super::report_error(
                        &error_message,
                        error.as_string().unwrap_or_else(|| {
                            "Could not save the selected devices.".to_string()
                        }),
                    ),
                }
                saving_selection.set(false);
            });
        })
    };

    html! {
        <>
            <h1 class="text-2xl font-bold text-left">{"Audio Device Management"}</h1>
            <div class="settings-list mt-4 flex w-full flex-col gap-4 text-left">
                <section class="item-card">
                    <p>{format!("Current: {}", *current_device)}</p>
                </section>
                <section class="item-card">    
                    <p>{"Select tray devices and switch directly to any available device:"}</p>
                    <div class="flex flex-col gap-2 mt-2">
                        {for devices.iter().map(|device| {
                            let device_name = device.clone();
                            let selected = valid_devices.contains(device);
                            let is_current = current_device.as_str() == device.as_str();
                            let on_change = {
                                let on_device_selection = on_device_selection.clone();
                                let device_name = device_name.clone();
                                Callback::from(move |event: Event| {
                                    let input: HtmlInputElement = event.target_unchecked_into();
                                    on_device_selection.emit((device_name.clone(), input.checked()));
                                })
                            };
                            let on_switch = {
                                let on_switch_device = on_switch_device.clone();
                                Callback::from(move |_event: MouseEvent| {
                                    on_switch_device.emit(device_name.clone());
                                })
                            };
                            html! {
                                <div class="flex flex-row items-center justify-between gap-2">
                                    <label class="flex flex-row items-center gap-2">
                                        <input
                                            type="checkbox"
                                            checked={selected}
                                            disabled={*saving_selection}
                                            onchange={on_change}
                                        />
                                        <span>{device}</span>
                                    </label>
                                    <button
                                        onclick={on_switch}
                                        disabled={is_current || *saving_selection}
                                        class="theme-control device-switch-button disabled:opacity-50 py-2 px-3 rounded-lg">
                                        {if is_current { "Current" } else { "Switch" }}
                                    </button>
                                </div>
                            }
                        })}
                    </div>
                    if !error_message.is_empty() {
                        <p class="theme-error mt-2">{(*error_message).clone()}</p>
                    }
                </section>
            </div>
        </>
    }
}

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = ["window", "__TAURI__", "event"], js_name = listen)]
    async fn listen_to_event(event: &str, handler: &js_sys::Function) -> JsValue;
}
