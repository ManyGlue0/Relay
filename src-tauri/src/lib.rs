mod agent;
mod anthropic;
mod attachments;
mod chat;
mod commands;
mod db;
mod holster;
mod limits;
mod llm;
mod mcp;
mod secrets;
mod page;
mod settings;
mod skills;
mod taskbar;
mod update;
mod web;
mod window;

use std::path::PathBuf;
use std::sync::Arc;

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, WindowEvent};
use tauri_plugin_autostart::ManagerExt as _;

use crate::settings::{Prefs, Settings};

pub struct Core {
    pub prefs: Arc<Prefs>,
    pub db: db::Db,
    pub streams: chat::Streams,
    pub mcp: Arc<mcp::Mcp>,
    pub data_dir: PathBuf,
}

/// Side effects of a settings change.
pub fn apply_settings_change(app: &AppHandle, before: &Settings, after: &Settings) {
    if before.theme != after.theme {
        window::apply_theme(app, &after.theme);
    }
    if before.launch_at_startup != after.launch_at_startup {
        sync_autostart(app, after.launch_at_startup);
    }
}

fn sync_autostart(app: &AppHandle, enabled: bool) {
    // Dev builds would register target/debug; only touch autostart in release.
    if cfg!(debug_assertions) {
        return;
    }
    let al = app.autolaunch();
    let _ = if enabled { al.enable() } else { al.disable() };
}

/// Quits for real (closing the window only hides it, unless the user chose otherwise).
pub fn quit(app: &AppHandle) {
    window::save_bounds(app);
    if let Some(core) = app.try_state::<Arc<Core>>() {
        core.mcp.shutdown();
    }
    app.exit(0);
}

/// The window comes and goes (see page.rs): built at startup and whenever
/// it's needed again.
fn main_page(app: &AppHandle, prefs: &Arc<Prefs>) -> Arc<page::Page> {
    let prefs = prefs.clone();
    page::Page::new(
        app,
        page::Config {
            label: "main",
            build: Box::new(build_main_window),
            attach: Box::new(move |window| prepare_window(window, &prefs)),
            detach: Box::new(|| window::detach()),
            hidden: Box::new(window::is_hidden),
            ask: true,
        },
    )
}

fn prepare_window(window: &tauri::WebviewWindow, prefs: &Prefs) {
    let app = window.app_handle();
    window::install(app, prefs);
    let events_app = app.clone();
    let events_window = window.clone();
    window.on_window_event(move |event| match event {
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            let quit_on_close = events_app.try_state::<Arc<Core>>().is_some_and(|c| c.prefs.get().close_action == "quit");
            if quit_on_close {
                quit(&events_app);
            } else {
                window::hide(&events_app);
            }
        }
        WindowEvent::Focused(on) => window::set_focused(*on),
        WindowEvent::ThemeChanged(_) => window::apply_material(&events_window),
        _ => {}
    });
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open Relay", true, None::<&str>)?;
    let new_chat = MenuItem::with_id(app, "new", "New chat", true, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", "Settings…", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", "Quit Relay", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&open, &new_chat, &settings, &sep, &quit_item])?;
    TrayIconBuilder::with_id("relay")
        .icon(app.default_window_icon().cloned().expect("app icon"))
        .tooltip("Relay")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => window::show(app),
            "new" => {
                window::show(app);
                window::tell(app, "navigate", "new");
            }
            "settings" => {
                window::show(app);
                window::tell(app, "navigate", "settings");
            }
            "quit" => quit(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                window::toggle(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

/// The main window, from its config, with two guards on where its page can
/// go: it never leaves the app (`is_app_url`), and it never opens windows of
/// its own (a middle-click or "Open link in new window" on a link a model
/// wrote). Web links go to the browser instead.
fn build_main_window(app: &AppHandle) -> tauri::Result<tauri::WebviewWindow> {
    let Some(config) = app.config().app.windows.iter().find(|w| w.label == "main").cloned() else {
        return Err(tauri::Error::WindowNotFound);
    };
    let (popups, navigations) = (app.clone(), app.clone());
    tauri::WebviewWindowBuilder::from_config(app, &config)?
        .on_new_window(move |url, _| {
            open_outside(&popups, &url);
            tauri::webview::NewWindowResponse::Deny
        })
        .on_navigation(move |url| {
            let ok = is_app_url(url);
            if !ok {
                open_outside(&navigations, url);
            }
            ok
        })
        .build()
}

/// Relay's own pages: the bundled app (or, in dev builds, Vite on localhost).
fn is_app_url(url: &tauri::Url) -> bool {
    match url.scheme() {
        "tauri" => true,
        "about" => url.as_str() == "about:blank",
        "http" | "https" => match url.host_str() {
            Some("tauri.localhost") => true,
            Some("localhost" | "127.0.0.1") => cfg!(debug_assertions),
            _ => false,
        },
        _ => false,
    }
}

/// A web or mail link, in the app Windows uses for it; anything else is dropped.
fn open_outside(app: &AppHandle, url: &tauri::Url) {
    use tauri_plugin_opener::OpenerExt;
    if matches!(url.scheme(), "http" | "https" | "mailto") {
        let _ = app.opener().open_url(url.as_str(), None::<&str>);
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
/// `relay.exe --pdf-text <pdf> <out>`: reads a PDF's text in its own process (see attachments.rs).
pub fn pdf_text_main(pdf: &str, out: &str) {
    attachments::pdf_text_main(pdf, out);
}

pub fn run() {
    // Every HTTPS connection (model servers, MCP, web tools, the updater) goes
    // through rustls with aws-lc-rs: X25519MLKEM768, a hybrid post-quantum key
    // exchange, is offered first. Installed before anything builds a client:
    // the updater installs ring (no post-quantum exchange) when none is set.
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| window::show(app)))
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, Some(vec!["--autostart"])))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(update::Pending::default())
        // The microphone is for voice messages: Relay's own page asks only when
        // the mic button is pressed (Windows' privacy setting still applies).
        .on_permission_request(|_, kind| match kind {
            tauri::webview::PermissionKind::Microphone => tauri::webview::PermissionResponse::Allow,
            _ => tauri::webview::PermissionResponse::Default,
        })
        // Attachments, for the UI: http://relay.localhost/<id>/<file>.
        .register_asynchronous_uri_scheme_protocol("relay", |ctx, request, responder| {
            let root = ctx.app_handle().path().app_data_dir().map(|d| attachments::root(&d));
            std::thread::spawn(move || {
                let range = request.headers().get("range").and_then(|v| v.to_str().ok()).map(str::to_string);
                let response = match root {
                    Ok(root) => attachments::serve(&root, request.uri().path(), range.as_deref()),
                    Err(_) => tauri::http::Response::builder().status(404).body(Vec::new()).unwrap(),
                };
                responder.respond(response);
            });
        })
        .setup(|app| {
            let handle = app.handle().clone();
            // Release builds carry the updater's public key; local builds don't update.
            if update::enabled(&handle) {
                handle.plugin(tauri_plugin_updater::Builder::new().build())?;
            }
            let data_dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&data_dir)?;

            let prefs = Arc::new(Prefs::load(&data_dir));
            let settings = prefs.get();
            let db = db::Db::open(&data_dir.join("relay.db")).map_err(|e| format!("Couldn't open the chat database: {e}"))?;
            let core = Arc::new(Core {
                prefs: prefs.clone(),
                db,
                streams: chat::Streams::default(),
                mcp: mcp::Mcp::new(handle.clone()),
                data_dir: data_dir.clone(),
            });
            app.manage(core.clone());
            // Files no message holds any more (and not just attached in the composer).
            let gc = core.clone();
            std::thread::spawn(move || {
                if let Ok(keep) = gc.db.attachment_ids(None) {
                    attachments::collect(&attachments::root(&gc.data_dir), &keep, std::time::Duration::from_secs(24 * 3600));
                }
            });
            for server in core.db.mcp_servers().unwrap_or_default() {
                core.mcp.connect(server);
            }

            build_main_window(&handle)?;

            let page = main_page(&handle, &prefs);
            app.manage(page.clone());
            page.adopt(&app.get_webview_window("main").expect("main window"));

            build_tray(&handle)?;
            // Relay Dev (tauri.dev.json) runs beside the installed Relay and
            // never takes over its Holster tile.
            let side_by_side = app.config().identifier.ends_with(".dev");
            holster::start(handle.clone(), &data_dir, !side_by_side);
            sync_autostart(&handle, settings.launch_at_startup);
            // At sign-in Relay waits in the tray; otherwise it opens.
            if !std::env::args().any(|a| a == "--autostart") {
                window::show(&handle);
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            page::page_state,
            page::page_ready,
            page::page_answer,
            commands::app_info,
            commands::update_check,
            commands::update_install,
            commands::providers_probe,
            commands::icon_from_file,
            commands::get_settings,
            commands::update_settings,
            commands::system_prompt_preview,
            commands::providers_list,
            commands::provider_save,
            commands::provider_delete,
            commands::provider_test,
            commands::provider_refresh,
            commands::model_context,
            commands::model_caps,
            commands::model_caps_set,
            commands::attach_path,
            commands::attach_bytes,
            commands::attach_put,
            commands::attach_info,
            commands::attach_discard,
            commands::attach_open,
            commands::presets_list,
            commands::preset_save,
            commands::preset_delete,
            commands::mcp_list,
            commands::mcp_save,
            commands::mcp_env,
            commands::mcp_delete,
            commands::mcp_restart,
            commands::mcp_set_enabled,
            commands::mcp_set_policy,
            commands::mcp_import,
            commands::tool_decide,
            commands::skills_list,
            commands::skills_info,
            commands::skill_save,
            commands::skill_delete,
            commands::skill_set,
            commands::skill_import,
            commands::skills_open_folder,
            commands::chats_list,
            commands::chat_get,
            commands::chat_rename,
            commands::chat_pin,
            commands::chat_archive,
            commands::chat_delete,
            commands::chats_delete_all,
            commands::chat_set_model,
            commands::chat_set_options,
            commands::chat_send,
            commands::chat_edit,
            commands::chat_regenerate,
            commands::chat_continue,
            commands::chat_branch,
            commands::chat_stop,
            commands::streaming_chats,
            commands::chat_search,
            commands::agent_folder_info,
            commands::agent_open_folder,
            commands::tool_answer,
            commands::agent_blocked,
            commands::agent_all_changes,
            commands::agent_run_blocked,
            commands::agent_clear_blocked,
            commands::agent_folder_settings,
            commands::agent_set_folder_settings,
            commands::agent_processes,
            commands::agent_process_stop,
            commands::agent_restore,
            commands::agent_restore_preview,
            commands::chat_steer,
            commands::chat_unsteer,
            commands::agent_checkpoints,
            commands::agent_changes,
            commands::agent_file_versions,
            commands::agent_version_diff,
            commands::agent_restore_file,
            commands::agent_open_file,
            commands::model_check_tools,
            commands::agent_reload_instructions,
            commands::chat_markdown,
            commands::usage_stats,
            commands::holster_status,
            commands::holster_seen,
            commands::window_close,
            commands::app_quit,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Relay")
        .run(|app, event| {
            match event {
                // No window left only means the page is unloaded. Quitting (the
                // tray) comes with an exit code.
                tauri::RunEvent::ExitRequested { code: None, api, .. } => api.prevent_exit(),
                tauri::RunEvent::Exit => {
                    if let Some(core) = app.try_state::<Arc<Core>>() {
                        core.mcp.shutdown();
                        agent::psparse::stop();
                    }
                }
                _ => {}
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_stays_in_the_app() {
        let app = |u: &str| is_app_url(&tauri::Url::parse(u).unwrap());
        assert!(app("http://tauri.localhost/index.html") && app("tauri://localhost/") && app("about:blank"));
        for u in ["https://evil.example/login", "http://tauri.localhost.evil.example/", "file:///C:/x.html", "javascript:alert(1)", "http://relay.localhost/a/b"] {
            assert!(!app(u), "{u}");
        }
    }
}
