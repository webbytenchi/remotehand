mod api_gateway;
mod api_history;
mod api_server;
mod global_shortcut;
mod global_audio;
mod logging;
mod native_file_drop;
mod plugin_runtime;
mod plugins;
mod sftp;
mod sftp_native;
mod sftp_path;
mod startup_tray;
mod storage;
mod terminal;
mod vault;
mod vault_blob;
mod window_state;
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    Arc,
};
use tauri::{webview::PageLoadEvent, Manager};
use terminal::TerminalState;

#[tauri::command]
fn local_os() -> &'static str {
    std::env::consts::OS
}

#[tauri::command]
fn reveal_path(path: String) -> Result<(), String> {
    let path = std::path::PathBuf::from(path);
    if !path.exists() {
        return Err("path does not exist".to_string());
    }

    #[cfg(target_os = "windows")]
    let mut command = {
        let mut command = std::process::Command::new("explorer.exe");
        command.arg(&path);
        command
    };

    #[cfg(target_os = "linux")]
    let mut command = {
        let mut command = std::process::Command::new("xdg-open");
        command.arg(&path);
        command
    };

    #[cfg(target_os = "macos")]
    let mut command = {
        let mut command = std::process::Command::new("open");
        command.arg(&path);
        command
    };

    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    return Err("revealing paths is not supported on this platform".to_string());

    command.spawn().map_err(|error| error.to_string())?;
    Ok(())
}

#[tauri::command]
fn close_current_window(window: tauri::WebviewWindow) -> Result<(), String> {
    if window.label() == "main" {
        return Err("refusing to close main window".to_string());
    }
    window.close().map_err(|error| error.to_string())
}

#[tauri::command]
fn close_panel_popout(app: tauri::AppHandle, label: String) -> Result<(), String> {
    if !label.starts_with("panel-popout-") {
        return Err("refusing to close a non-panel popout window".to_string());
    }
    let window = app
        .get_webview_window(&label)
        .ok_or_else(|| format!("panel popout {label} is not available"))?;
    window.close().map_err(|error| error.to_string())
}

#[tauri::command]
fn close_panel_popouts(app: tauri::AppHandle) -> Result<(), String> {
    let popouts: Vec<_> = app
        .webview_windows()
        .into_iter()
        .filter(|(label, _)| label.starts_with("panel-popout-"))
        .map(|(_, window)| window)
        .collect();
    for popout in popouts {
        popout.close().map_err(|error| error.to_string())?;
    }
    Ok(())
}

#[tauri::command]
fn set_panel_popout_geometry(
    app: tauri::AppHandle,
    label: String,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
) -> Result<(), String> {
    if !label.starts_with("panel-popout-") {
        return Err("refusing to resize a non-panel popout window".to_string());
    }
    let window = app
        .get_webview_window(&label)
        .ok_or_else(|| format!("panel popout {label} is not available"))?;

    // Dockview serializes popout geometry from browser screenX/screenY and
    // innerWidth/innerHeight, which are CSS/logical pixels. Applying those
    // values as Tauri Physical* coordinates makes the window drift and shrink
    // on Windows when display scaling is above 100%, and the smaller result is
    // then serialized again on the next shutdown. Keep both sides in logical
    // units so the geometry round-trips without cumulative DPI scaling.
    window
        .set_size(tauri::LogicalSize::new(
            width.max(320) as f64,
            height.max(240) as f64,
        ))
        .map_err(|error| error.to_string())?;
    window
        .set_position(tauri::LogicalPosition::new(x as f64, y as f64))
        .map_err(|error| error.to_string())?;
    Ok(())
}

#[tauri::command]
fn hide_single_panel_popout(app: tauri::AppHandle) -> Result<(), String> {
    let mut popouts = app
        .webview_windows()
        .into_iter()
        .filter(|(label, _)| label.starts_with("panel-popout-"))
        .map(|(_, window)| window);
    let popout = popouts
        .next()
        .ok_or_else(|| "no panel popout is open".to_string())?;
    if popouts.next().is_some() {
        return Err("cannot identify a single panel popout".to_string());
    }
    popout.hide().map_err(|error| error.to_string())
}

#[tauri::command]
fn focus_main_window(app: tauri::AppHandle) -> Result<(), String> {
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| "main window is not available".to_string())?;
    if window.is_minimized().map_err(|error| error.to_string())? {
        window.unminimize().map_err(|error| error.to_string())?;
    }
    window.show().map_err(|error| error.to_string())?;
    window.set_focus().map_err(|error| error.to_string())
}

#[tauri::command]
fn focus_single_panel_popout(app: tauri::AppHandle) -> Result<(), String> {
    let mut popouts = app
        .webview_windows()
        .into_iter()
        .filter(|(label, _)| label.starts_with("panel-popout-"))
        .map(|(_, window)| window);
    let popout = popouts
        .next()
        .ok_or_else(|| "no panel popout is open".to_string())?;
    if popouts.next().is_some() {
        return Err("cannot identify a single panel popout".to_string());
    }
    if popout.is_minimized().map_err(|error| error.to_string())? {
        popout.unminimize().map_err(|error| error.to_string())?;
    }
    popout.show().map_err(|error| error.to_string())?;
    popout.set_focus().map_err(|error| error.to_string())
}

#[tauri::command]
fn prepare_drag_target_windows(app: tauri::AppHandle, source_label: String) -> Result<(), String> {
    if source_label != "main" && !source_label.starts_with("panel-popout-") {
        return Err("refusing to prepare drag targets for a non-RemoteHand window".to_string());
    }

    for (candidate_label, candidate) in app.webview_windows() {
        let is_workspace_window =
            candidate_label == "main" || candidate_label.starts_with("panel-popout-");
        if !is_workspace_window {
            continue;
        }
        candidate
            .set_always_on_top(candidate_label != source_label)
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

#[tauri::command]
fn raise_drag_target_window(app: tauri::AppHandle, label: String) -> Result<(), String> {
    if label != "main" && !label.starts_with("panel-popout-") {
        return Err("refusing to raise a non-RemoteHand window".to_string());
    }

    for (candidate_label, candidate) in app.webview_windows() {
        let is_workspace_window =
            candidate_label == "main" || candidate_label.starts_with("panel-popout-");
        if !is_workspace_window {
            continue;
        }
        candidate
            .set_always_on_top(candidate_label == label)
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

#[tauri::command]
fn release_drag_target_windows(app: tauri::AppHandle) -> Result<(), String> {
    for (label, window) in app.webview_windows() {
        if label == "main" || label.starts_with("panel-popout-") {
            window
                .set_always_on_top(false)
                .map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

#[tauri::command]
fn finish_drag_target_window(app: tauri::AppHandle, label: String) -> Result<(), String> {
    if label != "main" && !label.starts_with("panel-popout-") {
        return Err("refusing to focus a non-RemoteHand window".to_string());
    }

    release_drag_target_windows(app.clone())?;

    let window = app
        .get_webview_window(&label)
        .ok_or_else(|| format!("RemoteHand drag target is not available: {label}"))?;
    if window.is_minimized().map_err(|error| error.to_string())? {
        window.unminimize().map_err(|error| error.to_string())?;
    }
    window.show().map_err(|error| error.to_string())?;
    window.set_focus().map_err(|error| error.to_string())
}

#[tauri::command]
async fn show_pending_popout(app: tauri::AppHandle, focus: bool) -> Result<(), String> {
    let mut popouts: Vec<_> = app
        .webview_windows()
        .into_iter()
        .filter(|(label, _)| label.starts_with("panel-popout-"))
        .collect();
    popouts.sort_by_key(|(label, _)| {
        label
            .strip_prefix("panel-popout-")
            .and_then(|value| value.parse::<u64>().ok())
            .unwrap_or(0)
    });
    for (_, popout) in popouts.into_iter().rev() {
        if !popout.is_visible().map_err(|error| error.to_string())? {
            // Dockview has finished preparing the panel. Reapply native mute
            // after the new-window handoff, before the user can interact.
            // Only enforce this on platforms supporting native mute.
            #[cfg(any(target_os = "windows", target_os = "linux"))]
            global_audio::apply_ready_window(&popout).await?;
            popout.show().map_err(|error| error.to_string())?;
            #[cfg(target_os = "windows")]
            global_audio::trace_popout_audio(app.clone(), popout.label().to_string());
            if focus {
                popout.set_focus().map_err(|error| error.to_string())?;
            }
            return Ok(());
        }
    }
    Err("no hidden panel popout is waiting to be shown".to_string())
}
#[tauri::command]
fn open_external_url(url: String) -> Result<(), String> {
    const ALLOWED: [&str; 4] = [
        "https://github.com/webbytenchi/remotehand",
        "https://github.com/webbytenchi/remotehand/releases",
        "https://github.com/webbytenchi/remotehand/tree/main/docs",
        "https://github.com/webbytenchi/remotehand/blob/main/LICENSE",
    ];
    if !ALLOWED.contains(&url.as_str()) {
        return Err("external URL is not allowed".to_string());
    }

    #[cfg(target_os = "windows")]
    let mut command = std::process::Command::new("explorer.exe");
    #[cfg(target_os = "linux")]
    let mut command = std::process::Command::new("xdg-open");
    #[cfg(target_os = "macos")]
    let mut command = std::process::Command::new("open");

    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    return Err("opening external URLs is not supported on this platform".to_string());

    command
        .arg(&url)
        .spawn()
        .map_err(|error| format!("failed to open external URL: {error}"))?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let window_restored = Arc::new(AtomicBool::new(false));
    let page_loaded = Arc::new(AtomicBool::new(false));
    let load_window_restored = window_restored.clone();
    let load_page_loaded = page_loaded.clone();
    let setup_window_restored = window_restored.clone();
    let setup_page_loaded = page_loaded.clone();
    let startup_tray_state = startup_tray::StartupTrayState::default();
    let global_shortcut_state = global_shortcut::GlobalShortcutState::default();
    let vault_state = vault::VaultState::default();
    let start_hidden = startup_tray::should_minimize_at_startup();
    let popout_counter = Arc::new(AtomicU64::new(0));

    tauri::Builder::default()
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                if let Ok(true) = window.is_minimized() {
                    let _ = window.unminimize();
                }
                let _ = window.show();
                let _ = window.set_focus();
                if let Some(tray_state) = app.try_state::<startup_tray::StartupTrayState>() {
                    tray_state.sync_window_menu(app);
                }
            }
        }))
        .manage(api_server::ApiServerState::default())
        .manage(global_audio::AudioMuteState::load())
        .manage(TerminalState::default())
        .manage(plugin_runtime::PluginRuntimeState::default())
        .manage(sftp_native::PersistentSftpState::default())
        .manage(vault_state.clone())
        .manage(startup_tray_state.clone())
        .manage(global_shortcut_state.clone())
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .args(["--autostart"])
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            global_audio::global_audio_status,
            global_audio::set_global_audio_muted,
            storage::load_settings,
            api_server::api_server_configure,
            api_server::api_server_status,
            api_gateway::api_server_plugin_routes,
            api_gateway::api_server_set_plugin_routes_enabled,
            api_server::api_server_ipv4_addresses,
            api_server::api_server_copy_url,
            api_server::api_server_history,
            api_server::api_server_history_clear,
            api_server::api_server_history_set_limit,
            api_server::api_server_history_export,
            api_server::api_server_token,
            api_server::api_server_rotate_token,
            api_server::api_server_open_docs,
            api_server::api_server_pick_tls_file,
            storage::save_settings,
            storage::load_ui_contribution_layout,
            storage::save_ui_contribution_layout,
            storage::load_connections,
            storage::save_connections,
            storage::load_recent_activities,
            storage::save_recent_activities,
            storage::load_workspace,
            storage::save_workspace,
            storage::clear_workspace,
            plugins::plugin_install_from_zip,
            plugins::plugin_install_from_folder,
            plugins::plugin_list,
            plugins::plugin_read_panel_html,
            plugins::plugin_read_sidebar_icon,
            plugins::plugin_set_enabled,
            plugins::plugin_remove,
            plugin_runtime::plugin_runtime_call,
            plugin_runtime::plugin_runtime_call_start,
            plugin_runtime::plugin_runtime_call_status,
            plugin_runtime::plugin_runtime_call_forget,
            plugin_runtime::plugin_panel_session_get,
            plugin_runtime::plugin_panel_session_set,
            sftp::sftp_list,
            sftp::sftp_pick_upload_files,
            sftp::sftp_pick_download_folder,
            sftp::sftp_upload_many,
            sftp::sftp_download_many,
            sftp::sftp_download_entries,
            sftp::sftp_mkdir,
            sftp::sftp_rename_entry,
            sftp::sftp_move_entries,
            sftp::sftp_chmod_entries,
            sftp::sftp_delete_entries,
            sftp::sftp_download,
            sftp::sftp_upload,
            sftp::sftp_default_download_path,
            sftp_native::sftp_native_list,
            sftp_native::sftp_native_mkdir,
            sftp_native::sftp_native_rename_entry,
            sftp_native::sftp_native_move_entries,
            sftp_native::sftp_native_chmod_entries,
            sftp_native::sftp_native_delete_entries,
            sftp_native::sftp_native_upload_many,
            sftp_native::sftp_native_download_entries,
            sftp_native::sftp_native_cancel_transfer,
            sftp_native::sftp_native_disconnect,
            vault::vault_status,
            vault::vault_initialize,
            vault::vault_unlock,
            vault::vault_lock,
            vault::vault_set_auto_lock,
            vault::vault_resolve_plugin_access_request,
            vault::vault_store_secret,
            vault::vault_delete_secret,
            terminal::terminal_start,
            terminal::ssh_start,
            terminal::terminal_write,
            terminal::terminal_resize,
            terminal::terminal_close,
            local_os,
            open_external_url,
            reveal_path,
            close_current_window,
            close_panel_popout,
            close_panel_popouts,
            set_panel_popout_geometry,
            hide_single_panel_popout,
            focus_main_window,
            focus_single_panel_popout,
            prepare_drag_target_windows,
            raise_drag_target_window,
            release_drag_target_windows,
            finish_drag_target_window,
            show_pending_popout,
            startup_tray::set_startup_enabled,
            startup_tray::startup_enabled,
            startup_tray::set_tray_visible,
            startup_tray::set_close_to_tray,
            global_shortcut::set_global_shortcut,
        ])
        .on_tray_icon_event(|app, event| {
            startup_tray::handle_plugin_tray_event(app, event);
        })
        .on_page_load(move |webview, payload| {
            if payload.event() == PageLoadEvent::Finished
                && (webview.label() == "main" || webview.label().starts_with("panel-popout-"))
            {
                if let Some(window) = webview.app_handle().get_webview_window(webview.label()) {
                    global_audio::apply_new_window(&window);
                }
            }
            if webview.label() == "main" && payload.event() == PageLoadEvent::Finished {
                load_page_loaded.store(true, Ordering::Release);
                if load_window_restored.load(Ordering::Acquire) && !start_hidden {
                    if let Err(error) = webview.window().show() {
                        log::error!("Failed to show main window: {error}");
                    }
                    if let Some(tray_state) = webview
                        .app_handle()
                        .try_state::<startup_tray::StartupTrayState>()
                    {
                        tray_state.sync_window_menu(&webview.app_handle());
                    }
                }
            }
        })
        .setup(move |app| {
            let main_config = app
                .config()
                .app
                .windows
                .first()
                .cloned()
                .ok_or_else(|| std::io::Error::other("missing main window config"))?;
            let popout_app = app.handle().clone();
            let popout_counter = popout_counter.clone();
            let main_window = tauri::WebviewWindowBuilder::from_config(app.handle(), &main_config)
                .map_err(std::io::Error::other)?
                .on_new_window(move |url, features| {
                    let sequence = popout_counter.fetch_add(1, Ordering::Relaxed) + 1;
                    let label = format!("panel-popout-{sequence}");
                    let native_label = label.clone();
                    let init_script = format!(
                        "window.__REMOTEHAND_NATIVE_WINDOW_LABEL__ = {};",
                        serde_json::to_string(&native_label).expect("window label serializes")
                    );
                    let builder = tauri::WebviewWindowBuilder::new(
                        &popout_app,
                        label,
                        tauri::WebviewUrl::External(
                            "about:blank".parse().expect("valid about:blank URL"),
                        ),
                    )
                    .initialization_script(&init_script)
                    .disable_drag_drop_handler()
                    .window_features(features)
                    // Dockview first receives an about:blank native WebView, then
                    // navigates it to popout.html and moves the panel DOM into it.
                    // Keep that native window hidden so neither the blank WebView
                    // nor the intermediate unstyled panel can reach the screen.
                    .visible(false)
                    .title("RemoteHand Panel")
                    .on_document_title_changed(|window, title| {
                        let _ = window.set_title(&title);
                    });
                    match builder.build() {
                        Ok(window) => {
                            global_audio::apply_new_window(&window);
                            if let Err(error) = native_file_drop::install(&window) {
                                log::warn!(
                                    "Failed to install native file-drop bridge for popout: {error}"
                                );
                            }
                            tauri::webview::NewWindowResponse::Create { window }
                        }
                        Err(error) => {
                            log::error!("Failed to create panel popout for {url}: {error}");
                            tauri::webview::NewWindowResponse::Deny
                        }
                    }
                })
                .build()
                .map_err(std::io::Error::other)?;
            global_audio::apply_new_window(&main_window);
            native_file_drop::install(&main_window).map_err(std::io::Error::other)?;

            // Restore the native main-window geometry before slower startup work
            // (notably plugin runtime startup) can allow the frontend Dockview
            // workspace to initialize against the default window dimensions.
            // Dockview can then restore saved split proportions against the final
            // viewport size instead of only preserving the split topology.
            let tracker = window_state::WindowStateTracker::default();
            app.manage(tracker.clone());
            window_state::restore(app, &tracker).map_err(std::io::Error::other)?;

            startup_tray::install(&app.handle().clone(), &startup_tray_state)
                .map_err(std::io::Error::other)?;
            let saved = storage::load_settings().map_err(std::io::Error::other)?;
            if let Some(api) = app.try_state::<api_server::ApiServerState>() {
                api.set_app_handle(app.handle().clone()).map_err(std::io::Error::other)?;
                if let Err(error) = api.configure(saved.api_enabled, saved.api_port, &saved.api_bind_address, saved.api_tls_enabled, &saved.api_tls_certificate_path, &saved.api_tls_key_path) {
                    log::warn!("API server did not start: {error}");
                }
            }
            vault_state.set_auto_lock_minutes(saved.vault_auto_lock_minutes);
            vault_state.start_auto_lock_worker(app.handle().clone());
            startup_tray_state.set_close_to_tray(saved.minimize_to_tray_on_close);
            startup_tray_state
                .set_show_in_tray(app.handle(), saved.show_in_system_tray)
                .map_err(std::io::Error::other)?;
            app.handle()
                .plugin(logging::builder().map_err(std::io::Error::other)?.build())?;
            if let Err(error) = global_shortcut::configure(
                app.handle(),
                &global_shortcut_state,
                saved.global_shortcut_enabled,
                &saved.global_shortcut,
            ) {
                log::warn!("Failed to register global RemoteHand shortcut: {error}");
            }
            if let Some(runtime) = app.try_state::<plugin_runtime::PluginRuntimeState>() {
                runtime
                    .set_app_handle(app.handle().clone())
                    .map_err(std::io::Error::other)?;
                if let Err(error) = plugins::start_enabled_plugins(&runtime) {
                    log::error!("Failed to restore enabled plugins: {error}");
                }
            }
            setup_window_restored.store(true, Ordering::Release);
            if setup_page_loaded.load(Ordering::Acquire) && !start_hidden {
                if let Some(window) = app.get_webview_window("main") {
                    if let Err(error) = window.show() {
                        log::error!("Failed to show main window: {error}");
                    }
                    if let Some(tray_state) = app.try_state::<startup_tray::StartupTrayState>() {
                        tray_state.sync_window_menu(app.handle());
                    }
                }
            }
            log::info!("RemoteHand started");
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() != "main" {
                return;
            }
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let tray_state = window.state::<startup_tray::StartupTrayState>();
                if startup_tray::handle_close(window, &tray_state) {
                    api.prevent_close();
                    let _ = window.hide();
                    return;
                }

                if let Some(server) = window.app_handle().try_state::<api_server::ApiServerState>() {
                    if let Err(error) = server.flush_history() {
                        log::warn!("Could not flush API access history on exit: {error}");
                    }
                }

                // The main window is actually exiting. Dockview popouts are
                // independent native windows, so close them explicitly rather
                // than leaving empty shells behind after the main webview exits.
                let popout_labels: Vec<String> = window
                    .app_handle()
                    .webview_windows()
                    .keys()
                    .filter(|label| label.starts_with("panel-popout-"))
                    .cloned()
                    .collect();
                for label in popout_labels {
                    if let Some(popout) = window.app_handle().get_webview_window(&label) {
                        if let Err(error) = popout.close() {
                            log::warn!("Failed to close popout {label} during exit: {error}");
                        }
                    }
                }
            }
            let tracker = window.state::<window_state::WindowStateTracker>();
            window_state::handle_event(&tracker, window, event);
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
