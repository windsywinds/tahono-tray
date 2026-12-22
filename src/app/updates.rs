use super::invoke_command;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::spawn_local;
use web_sys::MouseEvent;
use yew::prelude::*;

fn report_update_error(
    error_message: &UseStateHandle<String>,
    details: impl Into<String>,
    summary: &'static str,
) {
    super::logger::Logger::error(details);
    error_message.set(summary.to_string());
}

#[function_component(Updates)]
pub fn updates() -> Html {
    let version = use_state(|| None::<String>);
    let available_version = use_state(|| None::<String>);
    let is_checking = use_state(|| false);
    let is_downloading = use_state(|| false);
    let is_installing = use_state(|| false);
    let status_message = use_state(String::new);
    let error_message = use_state(String::new);
    let install_failed = use_mut_ref(|| false);

    {
        let version = version.clone();
        let error_message = error_message.clone();
        use_effect_with((), move |_| {
            spawn_local(async move {
                match invoke_command("get_app_version", JsValue::NULL).await {
                    Ok(result) => match serde_wasm_bindgen::from_value::<String>(result) {
                        Ok(current_version) => version.set(Some(current_version)),
                        Err(error) => report_update_error(
                            &error_message,
                            format!("Could not decode the current app version: {error}"),
                            "Unable to read current app version",
                        ),
                    },
                    Err(error) => report_update_error(
                        &error_message,
                        format!("Could not read the current app version: {error:?}"),
                        "Unable to read current app version",
                    ),
                }
            });
            || {}
        });
    }

    {
        let is_downloading = is_downloading.clone();
        let is_installing = is_installing.clone();
        let status_message = status_message.clone();
        let error_message = error_message.clone();
        let install_failed = install_failed.clone();
        use_effect_with((), move |_| {
            spawn_local(async move {
                let closure = Closure::<dyn FnMut(JsValue)>::new(move |event_obj: JsValue| {
                    if let Ok(payload) = js_sys::Reflect::get(&event_obj, &"payload".into()) {
                        if let Ok(message) = serde_wasm_bindgen::from_value::<String>(payload) {
                            *install_failed.borrow_mut() = true;
                            is_downloading.set(false);
                            is_installing.set(false);
                            status_message.set(String::new());
                            report_update_error(
                                &error_message,
                                message,
                                "Update installation failed",
                            );
                        }
                    }
                });
                let _unlisten = listen_to_event(
                    "update-install-failed",
                    closure.as_ref().unchecked_ref(),
                )
                .await;
                closure.forget();
            });
            || {}
        });
    }

    let on_check_or_download = {
        let available_version = available_version.clone();
        let is_checking = is_checking.clone();
        let is_downloading = is_downloading.clone();
        let is_installing = is_installing.clone();
        let status_message = status_message.clone();
        let error_message = error_message.clone();
        let install_failed = install_failed.clone();
        Callback::from(move |_event: MouseEvent| {
            if *is_checking || *is_downloading || *is_installing {
                return;
            }

            error_message.set(String::new());
            status_message.set(String::new());
            *install_failed.borrow_mut() = false;

            if (*available_version).is_some() {
                let is_downloading = is_downloading.clone();
                let is_installing = is_installing.clone();
                let status_message = status_message.clone();
                let error_message = error_message.clone();
                let install_failed = install_failed.clone();
                is_downloading.set(true);
                spawn_local(async move {
                    match invoke_command("download_update", JsValue::NULL).await {
                        Ok(result) => match serde_wasm_bindgen::from_value::<String>(result) {
                            Ok(_) => {
                                if !*install_failed.borrow() {
                                    is_installing.set(true);
                                    status_message.set(
                                        "The installer is running. Tahono Tray will restart after the update succeeds."
                                            .to_string(),
                                    );
                                    super::logger::Logger::info(
                                        "Update installer started.",
                                    );
                                }
                            }
                            Err(error) => report_update_error(
                                &error_message,
                                format!("Could not decode the downloaded update location: {error}"),
                                "Unable to save downloaded update",
                            ),
                        },
                        Err(error) => report_update_error(
                            &error_message,
                            format!("Could not download the update: {error:?}"),
                            "Unable to download update",
                        ),
                    }
                    is_downloading.set(false);
                });
            } else {
                let available_version = available_version.clone();
                let is_checking = is_checking.clone();
                let status_message = status_message.clone();
                let error_message = error_message.clone();
                is_checking.set(true);
                spawn_local(async move {
                    match invoke_command("check_for_updates", JsValue::NULL).await {
                        Ok(result) => {
                            match serde_wasm_bindgen::from_value::<Option<String>>(result) {
                                Ok(Some(new_version)) => {
                                    status_message
                                        .set(format!("Version {new_version} is available."));
                                    available_version.set(Some(new_version));
                                }
                                Ok(None) => {
                                    status_message.set("You're using the latest version.".to_string());
                                    available_version.set(None);
                                }
                                Err(error) => report_update_error(
                                    &error_message,
                                    format!("Could not decode the update check result: {error}"),
                                    "Unable to check for updates",
                                ),
                            }
                        }
                        Err(error) => report_update_error(
                            &error_message,
                            format!("Could not check for updates: {error:?}"),
                            "Unable to reach update server",
                        ),
                    }
                    is_checking.set(false);
                });
            }
        })
    };

    html! {
        <>
            <h1 class="text-2xl font-bold text-left">{"Updates"}</h1>
            <div class="settings-list mt-4 flex w-full flex-col gap-4">
                <section class="item-card flex flex-col gap-4">
                    <div class="flex flex-row justify-between gap-4">
                        <p>{"Current version"}</p>
                        <p class="font-bold">{version.as_deref().unwrap_or("Loading...")}</p>
                    </div>

                    
                </section>
                <div class="flex w-full items-center justify-end gap-2">
                        if !error_message.is_empty() {
                            <span
                                class="update-error-indicator"
                                role="img"
                                aria-label="Update error"
                                title={(*error_message).clone()}>
                                {"!"}
                            </span>
                        }
                        <button
                            type="button"
                            class="theme-control w-48 whitespace-nowrap py-2 px-3 rounded-lg disabled:opacity-50"
                            disabled={*is_checking || *is_downloading || *is_installing}
                            onclick={on_check_or_download}>
                            {
                                if *is_checking {
                                    "Checking..."
                                } else if *is_downloading {
                                    "Downloading..."
                                } else if *is_installing {
                                    "Installing..."
                                } else if available_version.is_some() {
                                    "Download & Update"
                                } else {
                                    "Check for Updates"
                                }
                            }
                        </button>
                    </div>
                    if !status_message.is_empty() {
                        <p>{(*status_message).clone()}</p>
                    }
            </div>
        </>
    }
}

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = ["window", "__TAURI__", "event"], js_name = listen)]
    async fn listen_to_event(event: &str, handler: &js_sys::Function) -> JsValue;
}
