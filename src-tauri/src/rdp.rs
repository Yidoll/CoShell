use coshell_core::rdp::session::{
    RdpConnect, RdpFrame, RdpInput as SessionInput, RdpLogin, RdpSessionEvent,
};
use coshell_core::{
    desktop_runtime::DesktopRuntime,
    rdp::{RdpInput, RdpProfile},
};
use coshell_platform::rdp::{self, LaunchError};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, OnceLock},
};
use tauri::{
    ipc::{Channel, Response},
    Manager, State, WebviewWindow,
};

use crate::rdp_frames::FrameGate;

#[derive(Clone, Default)]
pub(crate) struct RdpFrames(Arc<Mutex<HashMap<String, Arc<Mutex<FrameGate>>>>>);

#[tauri::command]
pub(crate) fn rdp_mode() -> &'static str {
    mode_for(std::env::consts::OS, rdp::supported())
}

fn mode_for(os: &str, supported: bool) -> &'static str {
    match (os, supported) {
        ("macos", true) => "embedded",
        ("windows", true) => "external",
        _ => "unsupported",
    }
}

fn require_embedded() -> Result<(), &'static str> {
    (rdp_mode() == "embedded")
        .then_some(())
        .ok_or("RDP_UNSUPPORTED")
}

fn require_support() -> Result<(), String> {
    if rdp::supported() {
        Ok(())
    } else {
        Err("RDP_UNSUPPORTED".into())
    }
}

#[tauri::command]
pub(crate) fn rdp_supported() -> bool {
    rdp::supported()
}

#[tauri::command]
pub(crate) async fn rdp_list(
    runtime: State<'_, DesktopRuntime>,
) -> Result<Vec<RdpProfile>, String> {
    require_support()?;
    runtime.rdp_list().await
}

#[tauri::command]
pub(crate) async fn rdp_save(
    runtime: State<'_, DesktopRuntime>,
    input: RdpInput,
) -> Result<RdpProfile, String> {
    require_support()?;
    runtime.rdp_save(input).await
}

#[tauri::command]
pub(crate) async fn rdp_delete(
    runtime: State<'_, DesktopRuntime>,
    id: String,
) -> Result<(), String> {
    require_support()?;
    runtime.rdp_delete(&id).await
}

#[tauri::command]
pub(crate) async fn rdp_launch(
    runtime: State<'_, DesktopRuntime>,
    id: String,
) -> Result<&'static str, String> {
    if rdp_mode() != "external" {
        return Err("RDP_UNSUPPORTED".into());
    }
    let profile = runtime.rdp_get(&id).await?;
    tauri::async_runtime::spawn_blocking(move || rdp::launch(&profile.host, profile.port))
        .await
        .map_err(|_| "RDP_LAUNCH_FAILED".to_owned())?
        .map(|()| "windows")
        .map_err(|error| {
            match error {
                LaunchError::Unsupported => "RDP_UNSUPPORTED",
                LaunchError::InvalidHost => "RDP_INVALID_HOST",
                LaunchError::InvalidPort => "RDP_INVALID_PORT",
                LaunchError::ClientMissing => "RDP_CLIENT_MISSING",
                LaunchError::Denied => "RDP_LAUNCH_DENIED",
                LaunchError::Failed => "RDP_LAUNCH_FAILED",
            }
            .to_owned()
        })
}

fn frame_payload(frame: RdpFrame) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(16 + frame.rgba.len());
    bytes.extend_from_slice(&frame.sequence.to_le_bytes());
    for field in [
        frame.width,
        frame.height,
        frame.x,
        frame.y,
        frame.region_width,
        frame.region_height,
    ] {
        bytes.extend_from_slice(&field.to_le_bytes());
    }
    bytes.extend_from_slice(&frame.rgba);
    bytes
}

#[tauri::command]
pub(crate) async fn rdp_connect(
    window: WebviewWindow,
    runtime: State<'_, DesktopRuntime>,
    registry: State<'_, RdpFrames>,
    profile_id: String,
    events: Channel<RdpSessionEvent>,
    frames: Channel<Response>,
) -> Result<RdpConnect, String> {
    require_embedded()?;
    let registry = registry.inner().clone();
    let on_event_registry = registry.clone();
    let gate = Arc::new(Mutex::new(FrameGate::default()));
    let on_frame_gate = Arc::clone(&gate);
    let session_id = Arc::new(OnceLock::new());
    let event_session_id = Arc::clone(&session_id);
    let sessions = runtime.rdp_sessions().clone();
    let owner = window.label().to_owned();
    let result = runtime
        .rdp_connect(
            window.label(),
            &profile_id,
            move |event| {
                if let RdpSessionEvent::Connecting { session_id } = &event {
                    let _ = event_session_id.set(session_id.clone());
                }
                if let RdpSessionEvent::Disconnected { session_id }
                | RdpSessionEvent::Failed { session_id, .. } = &event
                {
                    if let Ok(mut gates) = on_event_registry.0.lock() {
                        gates.remove(session_id);
                    }
                }
                let _ = events.send(event);
            },
            move |frame| {
                if let Ok(mut gate) = on_frame_gate.lock() {
                    let full = frame.x == 0
                        && frame.y == 0
                        && frame.region_width == frame.width
                        && frame.region_height == frame.height;
                    if gate.offer(frame.sequence, full) {
                        if frames.send(Response::new(frame_payload(frame))).is_err() {
                            if let Some(id) = session_id.get() {
                                let (sessions, owner, id) =
                                    (sessions.clone(), owner.clone(), id.clone());
                                tauri::async_runtime::spawn(async move {
                                    let _ = sessions.disconnect(&owner, &id).await;
                                });
                            }
                        }
                    }
                }
            },
        )
        .await?;
    if !result.reused {
        if window
            .app_handle()
            .get_webview_window(window.label())
            .is_none()
        {
            let _ = runtime
                .rdp_sessions()
                .disconnect(window.label(), &result.session_id)
                .await;
            return Err("RDP_SESSION_CLOSED".into());
        }
        let mut gates = registry.0.lock().map_err(|_| "RDP_SESSION_FAILED")?;
        if runtime
            .rdp_sessions()
            .authorize(window.label(), &result.session_id)
            .is_ok()
        {
            gates.insert(result.session_id.clone(), gate);
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::mode_for;

    #[test]
    fn distinguishes_embedded_macos_external_windows_and_ineligible_hosts() {
        assert_eq!(mode_for("macos", true), "embedded");
        assert_eq!(mode_for("macos", false), "unsupported");
        assert_eq!(mode_for("windows", true), "external");
        assert_eq!(mode_for("linux", false), "unsupported");
    }
}

#[tauri::command]
pub(crate) async fn rdp_frame_ack(
    window: WebviewWindow,
    runtime: State<'_, DesktopRuntime>,
    registry: State<'_, RdpFrames>,
    session_id: String,
    sequence: u32,
) -> Result<(), &'static str> {
    require_embedded()?;
    let sessions = runtime.rdp_sessions();
    sessions.authorize(window.label(), &session_id)?;
    let gate = registry
        .0
        .lock()
        .map_err(|_| "RDP_SESSION_FAILED")?
        .get(&session_id)
        .cloned();
    let refresh = match gate {
        Some(gate) => gate
            .lock()
            .map_err(|_| "RDP_SESSION_FAILED")?
            .acknowledge(sequence),
        None => false,
    };
    if refresh {
        sessions.refresh(window.label(), &session_id).await?;
    }
    Ok(())
}

#[tauri::command]
pub(crate) fn rdp_confirm(
    window: WebviewWindow,
    runtime: State<'_, DesktopRuntime>,
    session_id: String,
    fingerprint: String,
    accepted: bool,
) -> Result<(), &'static str> {
    require_embedded()?;
    runtime
        .rdp_sessions()
        .confirm(window.label(), &session_id, &fingerprint, accepted)
}

#[tauri::command]
pub(crate) fn rdp_login(
    window: WebviewWindow,
    runtime: State<'_, DesktopRuntime>,
    session_id: String,
    login: RdpLogin,
) -> Result<(), &'static str> {
    require_embedded()?;
    runtime
        .rdp_sessions()
        .login(window.label(), &session_id, login)
}

#[tauri::command]
pub(crate) async fn rdp_input(
    window: WebviewWindow,
    runtime: State<'_, DesktopRuntime>,
    session_id: String,
    input: SessionInput,
) -> Result<(), &'static str> {
    require_embedded()?;
    runtime
        .rdp_sessions()
        .input(window.label(), &session_id, input)
        .await
}

#[tauri::command]
pub(crate) async fn rdp_refresh(
    window: WebviewWindow,
    runtime: State<'_, DesktopRuntime>,
    session_id: String,
) -> Result<(), &'static str> {
    require_embedded()?;
    runtime
        .rdp_sessions()
        .refresh(window.label(), &session_id)
        .await
}

#[tauri::command]
pub(crate) async fn rdp_disconnect(
    window: WebviewWindow,
    runtime: State<'_, DesktopRuntime>,
    session_id: String,
) -> Result<(), &'static str> {
    require_embedded()?;
    runtime
        .rdp_sessions()
        .disconnect(window.label(), &session_id)
        .await
}

#[tauri::command]
pub(crate) async fn rdp_remove_credentials(
    runtime: State<'_, DesktopRuntime>,
    profile_id: String,
) -> Result<(), String> {
    require_embedded()?;
    runtime.rdp_remove_credentials(&profile_id).await
}
