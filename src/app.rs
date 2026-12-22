mod devices;
mod debug;
mod hotkeys;
mod logger;
mod settings;
mod updates;

use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{spawn_local, JsFuture};
use web_sys::MouseEvent;
use yew::prelude::*;

const THEME_STORAGE_KEY: &str = "Tahono Tray.theme";

#[derive(Clone, Copy, PartialEq)]
pub enum Theme {
    Dark,
    Light,
}

impl Theme {
    fn as_str(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        match value {
            "dark" => Some(Self::Dark),
            "light" => Some(Self::Light),
            _ => None,
        }
    }
}

fn load_saved_theme() -> Result<Option<Theme>, String> {
    let window = web_sys::window().ok_or_else(|| "Could not access the app window.".to_string())?;
    let storage = window
        .local_storage()
        .map_err(|_| "Could not access saved theme preferences.".to_string())?
        .ok_or_else(|| "Theme preference storage is unavailable.".to_string())?;
    let saved_theme = storage
        .get_item(THEME_STORAGE_KEY)
        .map_err(|_| "Could not load the saved theme.".to_string())?;

    match saved_theme {
        Some(value) => Theme::parse(&value)
            .map(Some)
            .ok_or_else(|| "The saved theme value is invalid.".to_string()),
        None => Ok(None),
    }
}

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = ["window", "__TAURI__", "core"])]
    fn invoke(cmd: &str, args: JsValue) -> js_sys::Promise;

    #[wasm_bindgen(js_namespace = ["window", "__TAURI__", "event"], js_name = listen)]
    async fn listen_to_event(event: &str, handler: &js_sys::Function) -> JsValue;

    #[wasm_bindgen(js_namespace = ["window", "__TAURI__", "window"], js_name = getCurrentWindow)]
    fn get_current_window() -> JsValue;
}

async fn invoke_command(cmd: &str, args: JsValue) -> Result<JsValue, JsValue> {
    JsFuture::from(invoke(cmd, args)).await
}

pub(super) fn report_error(error_message: &UseStateHandle<String>, message: impl Into<String>) {
    let message = message.into();
    logger::Logger::error(message.clone());
    error_message.set(message);
}

fn save_theme_preference(theme: Theme, error_message: UseStateHandle<String>) {
    let args = serde_wasm_bindgen::to_value(&serde_json::json!({
        "theme": theme.as_str()
    }))
    .unwrap();
    spawn_local(async move {
        if let Err(error) = invoke_command("set_application_theme", args).await {
            report_error(
                &error_message,
                error
                    .as_string()
                    .unwrap_or_else(|| "Could not save the theme preference.".to_string()),
            );
        }
    });
}

#[derive(Clone, Copy, PartialEq)]
enum Panel {
    Settings,
    Devices,
    Hotkeys,
    Updates,
    Debug,
}

#[function_component(App)]
pub fn app() -> Html {
    let active_panel = use_state(|| Panel::Settings);
    let error_message = use_state(String::new);
    let theme = use_state(|| Theme::Dark);
    let theme_loaded = use_state(|| false);

    {
        let theme = theme.clone();
        let theme_loaded = theme_loaded.clone();
        let error_message = error_message.clone();
        use_effect_with((), move |_| {
            let theme = theme.clone();
            let theme_loaded = theme_loaded.clone();
            let error_message = error_message.clone();
            spawn_local(async move {
                let saved_theme = match invoke_command("get_application_theme", JsValue::NULL).await
                {
                    Ok(result) => match serde_wasm_bindgen::from_value::<Option<String>>(result) {
                        Ok(Some(value)) => match Theme::parse(&value) {
                            Some(theme) => theme,
                            None => {
                                report_error(
                                    &error_message,
                                    "The saved theme value is invalid.",
                                );
                                Theme::Dark
                            }
                        },
                        Ok(None) => match load_saved_theme() {
                            Ok(Some(theme)) => {
                                save_theme_preference(theme, error_message.clone());
                                theme
                            }
                            Ok(None) => Theme::Dark,
                            Err(message) => {
                                report_error(&error_message, message);
                                Theme::Dark
                            }
                        },
                        Err(_) => {
                            report_error(
                                &error_message,
                                "Could not read the saved theme preference.",
                            );
                            Theme::Dark
                        }
                    },
                    Err(error) => {
                        report_error(
                            &error_message,
                            error
                                .as_string()
                                .unwrap_or_else(|| "Could not load the saved theme.".to_string()),
                        );
                        Theme::Dark
                    }
                };
                theme.set(saved_theme);
                theme_loaded.set(true);
            });
            || {}
        });
    }

    {
        let error_message = error_message.clone();
        use_effect_with((), move |_| {
            spawn_local(async move {
                match invoke_command("activate_saved_hotkeys", JsValue::NULL).await {
                    Ok(_) => logger::Logger::info("Saved hotkeys activated."),
                    Err(error) => report_error(
                        &error_message,
                        error.as_string().unwrap_or_else(|| {
                            "Could not activate saved hotkeys.".to_string()
                        }),
                    ),
                }
            });
            || {}
        });
    }

    {
        let error_message = error_message.clone();
        use_effect_with((), move |_| {
            spawn_local(async move {
                let closure = Closure::<dyn FnMut(JsValue)>::new(move |event_obj: JsValue| {
                    if let Ok(payload) = js_sys::Reflect::get(&event_obj, &"payload".into()) {
                        if let Ok(message) = serde_wasm_bindgen::from_value::<String>(payload) {
                            report_error(
                                &error_message,
                                format!("Hotkey action failed: {message}"),
                            );
                        }
                    }
                });
                let _unlisten = listen_to_event(
                    "hotkey-error",
                    closure.as_ref().unchecked_ref(),
                )
                .await;
                closure.forget();
            });
            || {}
        });
    }

    let on_theme_change = {
        let theme = theme.clone();
        let error_message = error_message.clone();
        Callback::from(move |new_theme: Theme| {
            let theme = theme.clone();
            let error_message = error_message.clone();
            let args = serde_wasm_bindgen::to_value(&serde_json::json!({
                "theme": new_theme.as_str()
            }))
            .unwrap();
            spawn_local(async move {
                match invoke_command("set_application_theme", args).await {
                    Ok(_) => {
                        theme.set(new_theme);
                        error_message.set(String::new());
                        logger::Logger::info(format!(
                            "Theme changed to {}.",
                            new_theme.as_str()
                        ));
                    }
                    Err(error) => report_error(
                        &error_message,
                        error.as_string().unwrap_or_else(|| {
                            "Could not save the theme preference.".to_string()
                        }),
                    ),
                }
            });
        })
    };

    let on_devices = {
        let active_panel = active_panel.clone();
        Callback::from(move |_event: MouseEvent| active_panel.set(Panel::Devices))
    };
    let on_settings = {
        let active_panel = active_panel.clone();
        Callback::from(move |_event: MouseEvent| active_panel.set(Panel::Settings))
    };
    let on_hotkeys = {
        let active_panel = active_panel.clone();
        Callback::from(move |_event: MouseEvent| active_panel.set(Panel::Hotkeys))
    };
    let on_updates = {
        let active_panel = active_panel.clone();
        Callback::from(move |_event: MouseEvent| active_panel.set(Panel::Updates))
    };
    let on_debug = {
        let active_panel = active_panel.clone();
        Callback::from(move |_event: MouseEvent| active_panel.set(Panel::Debug))
    };
    let on_close = Callback::from(move |_event: MouseEvent| {
        let window_instance = get_current_window();
        if let Some(hide_fn) = js_sys::Reflect::get(&window_instance, &"hide".into()).ok() {
            if let Some(func) = hide_fn.dyn_ref::<js_sys::Function>() {
                let _ = func.call0(&window_instance);
            }
        }
    });
    let on_minimize = {
        let error_message = error_message.clone();
        Callback::from(move |_event: MouseEvent| {
            let error_message = error_message.clone();
            spawn_local(async move {
                if let Err(error) = invoke_command("minimize_window", JsValue::NULL).await {
                    report_error(
                        &error_message,
                        error.as_string().unwrap_or_else(|| {
                            "Could not minimize the window.".to_string()
                        }),
                    );
                } else {
                    error_message.set(String::new());
                }
            });
        })
    };

    html! {
        <div class="app h-full w-full pt-[36px]" data-theme={theme.as_str()}>
            <header class="titlebar flex flex-row w-full h-[36px]">
                <div>{"Tahono Tray"}</div>
                <div class="flex flex-row h-full">
                    <button
                        onclick={on_minimize}
                        class="titlebar-button w-[40px] h-full"
                        id="minimize">
                        {"—"}
                    </button>
                    <button
                        onclick={on_close}
                        class="titlebar-button titlebar-close w-[40px] h-full"
                        id="close">
                        {"✕"}
                    </button>
                </div>
            </header>

            <main class="app-layout flex flex-row w-full h-full">
                <section class="app-sidebar flex flex-col h-full">
                    <div class="app-sidebar-menu w-full px-2">
                        <div class="flex flex-col w-full gap-4">
                            <button
                                onclick={on_settings}
                                class={classes!(
                                    "theme-nav-button", "nav-menu-button", "flex", "flex-row", "items-center",
                                    "w-full", "py-2", "gap-4", "rounded-lg",
                                    if *active_panel == Panel::Settings {
                                        "theme-nav-button-active"
                                    } else {
                                        ""
                                    }
                                )}
                                id="settings"
                                aria-label="Settings">
                                <span
                                    aria-hidden="true"
                                    class="nav-menu-icon w-5 pl-2 text-xl leading-none"
                                    style="font-family: 'Segoe MDL2 Assets', 'Segoe Fluent Icons', sans-serif;">
                                    {"\u{E713}"}
                                </span>
                                <p class="nav-label">{"Settings"}</p>
                            </button>
                            <button
                                onclick={on_devices}
                                class={classes!(
                                    "theme-nav-button", "nav-menu-button", "flex", "flex-row", "items-center",
                                    "w-full", "py-2", "gap-4", "rounded-lg",
                                    if *active_panel == Panel::Devices {
                                        "theme-nav-button-active"
                                    } else {
                                        ""
                                    }
                                )}
                                id="devices"
                                aria-label="Devices">
                                <span
                                    aria-hidden="true"
                                    class="nav-menu-icon w-5 pl-2 text-xl leading-none"
                                    style="font-family: 'Segoe MDL2 Assets', 'Segoe Fluent Icons', sans-serif;">
                                    {"\u{E7F5}"}
                                </span>
                                <p class="nav-label">{"Devices"}</p>
                            </button>
                            <button
                                onclick={on_hotkeys}
                                class={classes!(
                                    "theme-nav-button", "nav-menu-button", "flex", "flex-row", "items-center",
                                    "w-full", "py-2", "gap-4", "rounded-lg",
                                    if *active_panel == Panel::Hotkeys {
                                        "theme-nav-button-active"
                                    } else {
                                        ""
                                    }
                                )}
                                id="hotkeys"
                                aria-label="Hotkeys">
                                <span
                                    aria-hidden="true"
                                    class="nav-menu-icon w-5 pl-2 text-xl leading-none"
                                    style="font-family: 'Segoe MDL2 Assets', 'Segoe Fluent Icons', sans-serif;">
                                    {"\u{E765}"}
                                </span>
                                <p class="nav-label">{"Hotkeys"}</p>
                            </button>
                            <button
                                onclick={on_updates}
                                class={classes!(
                                    "theme-nav-button", "nav-menu-button", "flex", "flex-row", "items-center",
                                    "w-full", "py-2", "gap-4", "rounded-lg",
                                    if *active_panel == Panel::Updates {
                                        "theme-nav-button-active"
                                    } else {
                                        ""
                                    }
                                )}
                                id="updates"
                                aria-label="Updates">
                                <span
                                    aria-hidden="true"
                                    class="nav-menu-icon w-5 pl-2 text-xl leading-none"
                                    style="font-family: 'Segoe MDL2 Assets', 'Segoe Fluent Icons', sans-serif;">
                                    {"\u{E895}"}
                                </span>
                                <p class="nav-label">{"Updates"}</p>
                            </button>
                        </div>
                        <div class="w-full pb-2">
                            <button
                                onclick={on_debug}
                                class={classes!(
                                    "theme-nav-button", "nav-menu-button", "flex", "flex-row", "items-center",
                                    "w-full", "rounded-lg",
                                    if *active_panel == Panel::Debug {
                                        "theme-nav-button-active"
                                    } else {
                                        ""
                                    }
                                )}
                                id="debug"
                                aria-label="Debug">
                                <svg xmlns="http://www.w3.org/2000/svg" 
                                viewBox="0 0 22 22" 
                                class="pl-2"
                                width="36" 
                                height="36" 
                                fill="#383535">
                                    <path d="M4.6 15c-.9-2.6-.6-4.6-.5-5.4 2.4-1.5 5.3-2 8-1.3.7-.3 1.5-.5 2.3-.6-.1-.3-.2-.5-.3-.8h2l1.2-3.2-.9-.4-1 2.6h-1.8C13 4.8 12.1 4 11.1 3.4l2.1-2.1-.7-.7L10.1 3c-.7 0-1.5 0-2.3.1L5.4.7l-.7.7 2.1 2.1C5.7 4.1 4.9 4.9 4.3 6H2.5l-1-2.6-.9.4L1.8 7h2C3.3 8.3 3 9.6 3 11H1v1h2c0 1 .2 2 .5 3H1.8L.6 18.3l.9.3 1-2.7h1.4c.4.8 2.1 4.5 5.8 3.9-.3-.2-.5-.5-.7-.8-2.9 0-4.4-3.5-4.4-4zM9 3.9c2 0 3.7 1.6 4.4 3.8-2.9-1-6.2-.8-9 .6.7-2.6 2.5-4.4 4.6-4.4zm14.8 19.2l-4.3-4.3c2.1-2.5 1.8-6.3-.7-8.4s-6.3-1.8-8.4.7-1.8 6.3.7 8.4c2.2 1.9 5.4 1.9 7.7 0l4.3 4.3c.2.2.5.2.7 0 .2-.2.2-.5 0-.7zm-8.8-3c-2.8 0-5.1-2.3-5.1-5.1s2.3-5.1 5.1-5.1 5.1 2.3 5.1 5.1-2.3 5.1-5.1 5.1z"/>
                                    <g clip-path="url(#lens-clip)">
                                        <path d="M9.5 13.5 C 13.5 13.5, 16.5 15.8, 16.5 19.2" fill="none" stroke="#383535" stroke-width="1.3" stroke-linecap="round"/>
                                        <path d="M12.2 14.3 L 14.2 11.8 L 16.5 11.8" fill="none" stroke="#383535" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round"/>
                                        <path d="M10.5 16.5 C 12.5 16.5, 14 17.8, 14.2 19.8" fill="none" stroke="#383535" stroke-width="1" stroke-linecap="round" opacity="0.75"/>
                                    </g>

                                    <defs>
                                        <clipPath id="lens-clip">
                                        <circle cx="15" cy="15" r="4.4" />
                                        </clipPath>
                                    </defs>
                                </svg>
                            </button>
                        </div>
                    </div>
                </section>

                <section class="app-main-panel flex flex-col content ml-2">
                    if !error_message.is_empty() {
                        <p class="theme-error mt-2">{(*error_message).clone()}</p>
                    }
                    {
                        match *active_panel {
                            Panel::Devices => html! { <devices::Devices /> },
                            Panel::Debug => html! { <debug::Debug /> },
                            Panel::Hotkeys => html! { <hotkeys::Hotkeys /> },
                            Panel::Settings => html! {
                                <settings::Settings
                                    theme={*theme}
                                    theme_loaded={*theme_loaded}
                                    on_theme_change={on_theme_change.clone()}
                                />
                            },
                            Panel::Updates => html! { <updates::Updates /> },
                        }
                    }
                </section>
            </main>
        </div>
    }
}
