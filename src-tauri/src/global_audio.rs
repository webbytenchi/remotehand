//! Master mute for RemoteHand-owned WebViews. Do not change plugin volumes or OS audio.
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use tauri::{webview::PlatformWebview, AppHandle, Manager, WebviewWindow};
use tokio::sync::{oneshot, Mutex};

pub struct AudioMuteState {
    muted: AtomicBool,
    operation: Mutex<()>,
}

fn preference_path() -> Result<PathBuf, String> {
    Ok(crate::storage::data_root()?.join("config").join("global-audio.json"))
}

fn read_preference(path: &Path) -> Result<bool, String> {
    match fs::read_to_string(path) {
        Ok(contents) => serde_json::from_str(&contents).map_err(|e| e.to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.to_string()),
    }
}

fn write_preference(path: &Path, muted: bool) -> Result<(), String> {
    let parent = path.parent().ok_or("missing audio preference directory")?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let temporary = path.with_extension("json.tmp");
    fs::write(&temporary, if muted { "true" } else { "false" })
        .map_err(|e| e.to_string())?;
    fs::rename(&temporary, path).map_err(|e| e.to_string())
}

impl AudioMuteState {
    pub fn load() -> Self {
        let muted = preference_path().and_then(|path| read_preference(&path))
            .unwrap_or_else(|e| {
                log::warn!("Failed to load global audio preference: {e}");
                false
            });
        Self { muted: AtomicBool::new(muted), operation: Mutex::new(()) }
    }

    fn muted(&self) -> bool {
        self.muted.load(Ordering::Acquire)
    }
}

#[cfg(target_os = "windows")]
fn set_native_mute(webview: PlatformWebview, muted: bool, refresh: bool) -> Result<(), String> {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_8;
    use windows::core::Interface;
    // The platform callback runs on the WebView UI thread.
    unsafe {
        let core = webview.controller().CoreWebView2().map_err(|e| e.to_string())?;
        let audio: ICoreWebView2_8 = core.cast().map_err(|e| e.to_string())?;
        // The new-window handoff can retain IsMuted=true while losing
        // its effective mute. A redundant true write may be a no-op.
        // Only refresh at the hidden popout's ready/reveal boundary,
        // never during routine navigation or normal global toggles.
        if refresh && muted {
            audio.SetIsMuted(false).map_err(|e| e.to_string())?;
        }
        audio.SetIsMuted(muted).map_err(|e| e.to_string())
    }
}

#[cfg(target_os = "linux")]
fn set_native_mute(webview: PlatformWebview, muted: bool, _refresh: bool) -> Result<(), String> {
    use webkit2gtk::prelude::WebViewExt;
    webview.inner().set_is_muted(muted);
    Ok(())
}

#[cfg(not(any(target_os = "windows", target_os = "linux")))]
fn set_native_mute(_webview: PlatformWebview, _muted: bool, _refresh: bool) -> Result<(), String> {
    Err("Global audio mute is not supported on this platform".into())
}

// Temporary diagnostic: inspect the native flag and playback state without
// changing either. Sample only for a bounded interval after popout reveal.
#[cfg(target_os = "windows")]
fn native_audio_snapshot(webview: PlatformWebview) -> Result<(bool, bool), String> {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_8;
    use windows::core::Interface;
    unsafe {
        let core = webview.controller().CoreWebView2().map_err(|e| e.to_string())?;
        let audio: ICoreWebView2_8 = core.cast().map_err(|e| e.to_string())?;
        let mut muted = Default::default();
        let mut playing = Default::default();
        audio.IsMuted(&mut muted).map_err(|e| e.to_string())?;
        audio.IsDocumentPlayingAudio(&mut playing).map_err(|e| e.to_string())?;
        Ok((muted.as_bool(), playing.as_bool()))
    }
}

#[cfg(target_os = "windows")]
pub fn trace_popout_audio(app: AppHandle, popout_label: String) {
    tauri::async_runtime::spawn(async move {
        let mut previous = std::collections::HashMap::new();
        log::info!("AUDIO_TRACE start popout={popout_label}");
        for _ in 0..120 {
            if app.get_webview_window(&popout_label).is_none() {
                break;
            }
            for (label, window) in app.webview_windows() {
                let (tx, rx) = oneshot::channel();
                let state_app = app.clone();
                if let Err(error) = window.with_webview(move |webview| {
                    let desired = state_app.state::<AudioMuteState>().muted();
                    let snapshot = native_audio_snapshot(webview)
                        .map(|(muted, playing)| (desired, muted, playing));
                    let _ = tx.send(snapshot);
                }) {
                    log::warn!("AUDIO_TRACE callback error window={label}: {error}");
                    continue;
                }
                match tokio::time::timeout(Duration::from_secs(2), rx).await {
                    Ok(Ok(Ok(snapshot))) => {
                        if previous.insert(label.clone(), snapshot) != Some(snapshot) {
                            let (desired, muted, playing) = snapshot;
                            log::info!("AUDIO_TRACE window={label} desired={desired} native_muted={muted} playing={playing}");
                        }
                    }
                    Ok(Ok(Err(error))) => log::warn!("AUDIO_TRACE read error window={label}: {error}"),
                    _ => log::warn!("AUDIO_TRACE callback unavailable window={label}"),
                }
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        log::info!("AUDIO_TRACE end popout={popout_label}");
    });
}

// Read the latest shared state inside the UI callback, including for a popout
// created while a toggle is in flight.
fn queue_apply(window: &WebviewWindow, refresh: bool) -> Result<oneshot::Receiver<Result<(), String>>, String> {
    let app = window.app_handle().clone();
    let label = window.label().to_string();
    let (tx, rx) = oneshot::channel();
    window.with_webview(move |webview| {
        let muted = app.state::<AudioMuteState>().muted();
        let result = set_native_mute(webview, muted, refresh);
        log::info!("AUDIO_TRACE apply window={label} desired={muted} refresh={refresh} success={}", result.is_ok());
        if let Err(error) = &result {
            log::warn!("Global audio mute failed for {label}: {error}");
        }
        let _ = tx.send(result);
    }).map_err(|e| e.to_string())?;
    Ok(rx)
}

pub fn apply_new_window(window: &WebviewWindow) {
    if let Err(error) = queue_apply(window, false) {
        log::warn!("Failed to initialize global audio for {}: {error}", window.label());
    }
}

// The about:blank WebView used for Dockview's new-window handoff can
// lose its initial native mute setting during adoption/navigation. Reapply
// after the panel is ready, and wait for the UI callback before revealing it.
pub async fn apply_ready_window(window: &WebviewWindow) -> Result<(), String> {
    let rx = queue_apply(window, true)?;
    await_apply(rx).await
}

async fn await_apply(rx: oneshot::Receiver<Result<(), String>>) -> Result<(), String> {
    match tokio::time::timeout(Duration::from_secs(5), rx).await {
        Ok(Ok(result)) => result,
        Ok(Err(_)) => Err("WebView audio callback was cancelled".into()),
        Err(_) => Err("WebView audio callback timed out".into()),
    }
}

async fn apply_all(app: &AppHandle) -> Result<(), String> {
    let mut first_error = None;
    let mut pending = Vec::new();
    for (label, window) in app.webview_windows() {
        match queue_apply(&window, false) {
            Ok(rx) => pending.push((label, rx)),
            Err(error) => {
                if app.get_webview_window(&label).is_some() {
                    first_error.get_or_insert(error);
                }
            }
        }
    }
    for (label, rx) in pending {
        let result = await_apply(rx).await;
        if let Err(error) = result {
            // A popout closed during the toggle no longer has audio to mute.
            if app.get_webview_window(&label).is_some() {
                first_error.get_or_insert(format!("{label}: {error}"));
            }
        }
    }
    first_error.map_or(Ok(()), Err)
}

#[tauri::command]
pub fn global_audio_status(state: tauri::State<'_, AudioMuteState>) -> bool {
    state.muted()
}

#[tauri::command]
pub async fn set_global_audio_muted(app: AppHandle, muted: bool) -> Result<bool, String> {
    let state = app.state::<AudioMuteState>();
    let _guard = state.operation.lock().await;
    let previous = state.muted();
    state.muted.store(muted, Ordering::Release);
    let result = match apply_all(&app).await {
        Ok(()) => preference_path().and_then(|path| write_preference(&path, muted)),
        Err(error) => Err(error),
    };
    if let Err(error) = result {
        state.muted.store(previous, Ordering::Release);
        if let Err(rollback) = apply_all(&app).await {
            return Err(format!("{error}; audio rollback failed: {rollback}"));
        }
        return Err(error);
    }
    Ok(muted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_preference_defaults_to_unmuted_and_round_trips() {
        let directory = std::env::temp_dir().join(format!("remotehand-audio-test-{}", std::process::id()));
        let path = directory.join("audio.json");
        let _ = fs::remove_dir_all(&directory);
        assert!(!read_preference(&path).unwrap());
        write_preference(&path, true).unwrap();
        assert!(read_preference(&path).unwrap());
        write_preference(&path, false).unwrap();
        assert!(!read_preference(&path).unwrap());
        fs::write(&path, "invalid").unwrap();
        assert!(read_preference(&path).is_err());
        fs::remove_dir_all(directory).unwrap();
    }
}
