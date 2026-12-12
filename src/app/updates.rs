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
    let is_downloaded = use_state(|| false);
    let status_message = use_state(String::new);
    let error_message = use_state(String::new);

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

    let on_check_or_download = {
        let available_version = available_version.clone();
        let is_checking = is_checking.clone();
        let is_downloading = is_downloading.clone();
        let is_downloaded = is_downloaded.clone();
        let status_message = status_message.clone();
        let error_message = error_message.clone();
        Callback::from(move |_event: MouseEvent| {
            if *is_checking || *is_downloading || *is_downloaded {
                return;
            }

            error_message.set(String::new());
            status_message.set(String::new());

            if (*available_version).is_some() {
                let is_downloading = is_downloading.clone();
                let is_downloaded = is_downloaded.clone();
                let status_message = status_message.clone();
                let error_message = error_message.clone();
                is_downloading.set(true);
                spawn_local(async move {
                    match invoke_command("download_update", JsValue::NULL).await {
                        Ok(result) => match serde_wasm_bindgen::from_value::<String>(result) {
                            Ok(_) => {
                                is_downloaded.set(true);
                                status_message.set(
                                    "Update downloaded. Applying it is not implemented yet."
                                        .to_string(),
                                );
                                super::logger::Logger::info("Update downloaded.");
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
                            disabled={*is_checking || *is_downloading || *is_downloaded}
                            onclick={on_check_or_download}>
                            {
                                if *is_checking {
                                    "Checking..."
                                } else if *is_downloading {
                                    "Downloading..."
                                } else if *is_downloaded {
                                    "Downloaded"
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
