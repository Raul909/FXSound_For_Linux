//! The microphone, for the Microphone tab.
//!
//! The service starts and stops with the "Process my microphone" switch,
//! which only `set_mic_enabled` changes. Starting never blocks; stopping waits
//! for the audio server to give the system its microphone back, so that
//! command is async (off the GTK thread).

use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::state::AppState;
use crate::{mic, voice};

/// Shown when switching the microphone on or off didn't fully work. The
/// window translates them (`msg.micRestore`, `msg.micStopping` in i18n.js).
const MIC_RESTORE_FAILED: &str =
    "Couldn't give the system its microphone back. Choose one in your sound settings.";
const MIC_STILL_STOPPING: &str = "The microphone is still switching off. Try again in a moment.";

/// What the Microphone tab shows.
#[derive(serde::Serialize)]
pub struct MicView {
    enabled: bool,
    mode: voice::NoiseMode,
    auto_gain: bool,
    monitor: bool,
    status: Option<mic::MicStatus>,
    /// Why the last switch on or off didn't fully work.
    problem: Option<&'static str>,
}

fn mic_view(state: &AppState) -> MicView {
    let settings = state.settings.get().unwrap_or_default();
    let status = state
        .mic
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .map(mic::MicService::status);
    MicView {
        enabled: settings.mic.enabled,
        mode: settings.mic.mode,
        auto_gain: settings.mic.auto_gain,
        monitor: state.mic_monitor.load(Ordering::Relaxed),
        status,
        problem: *state.mic_problem.lock().unwrap_or_else(|e| e.into_inner()),
    }
}

fn voice_config(state: &AppState) -> mic::VoiceConfig {
    let settings = state.settings.get().unwrap_or_default();
    mic::VoiceConfig {
        mode: settings.mic.mode,
        auto_gain: settings.mic.auto_gain,
        monitor: state.mic_monitor.load(Ordering::Relaxed),
    }
}

/// Start or stop the microphone service to match the settings, and pass
/// the voice settings on to a running one. Waits at most `wait` for one that
/// is still stopping. Returns what went wrong, for the window.
pub fn sync(app: &AppHandle, wait: Duration) -> Option<&'static str> {
    let state = app.state::<AppState>();
    // Waited for before taking the slot, so the window is never held up.
    finish_stopping(&state, wait);
    let mut slot = state.mic.lock().unwrap_or_else(|e| e.into_inner());
    // Read under the lock: a call that waited for it must act on the switch
    // as it is now, or it could restart a microphone just switched off.
    let settings = state.settings.get().unwrap_or_default();
    match (settings.mic.enabled, slot.is_some()) {
        (true, false) => {
            // Two services would fight over the same devices.
            if state
                .mic_stopping
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .is_some()
            {
                log::warn!("The microphone is still switching off; not starting it yet");
                // Saved off before the lock is released, so no other command
                // (a mode change) can start it from the refused request.
                state.settings.update(|s| s.mic.enabled = false);
                return Some(MIC_STILL_STOPPING);
            }
            *state.mic_problem.lock().unwrap_or_else(|e| e.into_inner()) = None;
            let handle = app.clone();
            let store = Arc::clone(&state.settings);
            *slot = Some(mic::MicService::start(
                voice_config(&state),
                settings.mic.input.clone(),
                Arc::clone(&state.voice_levels),
                move |status| {
                    // A microphone picked in the system settings is followed
                    // and remembered, as for the output.
                    if status.preferred.is_some() {
                        store.update(|s| s.mic.input = status.preferred.clone());
                    }
                    let _ = handle.emit("mic-status", status);
                },
            ));
        }
        (false, true) => {
            state.mic_monitor.store(false, Ordering::Relaxed);
            let service = slot.take()?;
            drop(slot);
            let stop = service.shutdown(Duration::from_secs(3));
            state.voice_levels.reset();
            if stop == mic::Stop::Pending {
                // Kept until it is done, so nothing new starts meanwhile,
                // its result is still shown, and quitting still waits for it.
                *state.mic_stopping.lock().unwrap_or_else(|e| e.into_inner()) =
                    Some(Arc::new(service));
            } else {
                note_stop(&state, &stop);
            }
        }
        (true, true) => {
            if let Some(service) = slot.as_ref() {
                service.set_voice(voice_config(&state));
            }
        }
        (false, false) => {}
    }
    None
}

/// Remember how a stop went, for the window.
fn note_stop(state: &AppState, stop: &mic::Stop) {
    let mut problem = state.mic_problem.lock().unwrap_or_else(|e| e.into_inner());
    match stop {
        mic::Stop::Done => *problem = None,
        mic::Stop::Incomplete => *problem = Some(MIC_RESTORE_FAILED),
        mic::Stop::Pending => {}
    }
}

/// Wait up to `wait` for a microphone service that is still stopping. The
/// slot stays visible meanwhile (`sync` won't start another), but isn't
/// locked during the wait, so other commands never queue behind it.
fn finish_stopping(state: &AppState, wait: Duration) {
    let Some(service) = state
        .mic_stopping
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
    else {
        return;
    };
    let stop = service.finished(wait);
    if stop == mic::Stop::Pending {
        return;
    }
    // Only the caller that reaps it reports it: another may already have,
    // and a newer session must not get an older warning.
    let mut slot = state.mic_stopping.lock().unwrap_or_else(|e| e.into_inner());
    if slot.as_ref().is_some_and(|s| Arc::ptr_eq(s, &service)) {
        *slot = None;
        note_stop(state, &stop);
    }
}

#[tauri::command]
pub fn get_mic(state: State<AppState>) -> MicView {
    // A stop that finished since: show how it went.
    finish_stopping(&state, Duration::ZERO);
    mic_view(&state)
}

#[tauri::command]
pub async fn set_mic_enabled(app: AppHandle, enabled: bool) -> MicView {
    let state = app.state::<AppState>();
    state.settings.update(|s| s.mic.enabled = enabled);
    // If it couldn't start, sync has switched it back off.
    let problem = sync(&app, Duration::from_secs(3));
    let view = mic_view(&state);
    MicView {
        problem: problem.or(view.problem),
        ..view
    }
}

#[tauri::command]
pub fn set_mic_mode(app: AppHandle, mode: voice::NoiseMode) -> MicView {
    let state = app.state::<AppState>();
    state.settings.update(|s| s.mic.mode = mode);
    sync(&app, Duration::ZERO);
    mic_view(&state)
}

#[tauri::command]
pub fn set_mic_auto_gain(app: AppHandle, enabled: bool) -> MicView {
    let state = app.state::<AppState>();
    state.settings.update(|s| s.mic.auto_gain = enabled);
    sync(&app, Duration::ZERO);
    mic_view(&state)
}

#[tauri::command]
pub fn set_mic_monitor(app: AppHandle, enabled: bool) -> MicView {
    let state = app.state::<AppState>();
    state.mic_monitor.store(enabled, Ordering::Relaxed);
    sync(&app, Duration::ZERO);
    mic_view(&state)
}

#[tauri::command]
pub fn set_mic_input(state: State<AppState>, source: Option<String>) {
    let source = source.filter(|s| !s.is_empty());
    state.settings.update(|s| s.mic.input = source.clone());
    if let Some(service) = state.mic.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        service.set_input(source);
    }
}

#[derive(serde::Serialize)]
pub struct MicLevels {
    input: f32,
    output: f32,
    voice: f32,
}

/// The meters. Cheap: three atomics, no audio-server request.
#[tauri::command]
pub fn get_mic_levels(state: State<AppState>) -> MicLevels {
    let (input, output, voice) = state.voice_levels.read();
    MicLevels {
        input,
        output,
        voice,
    }
}
