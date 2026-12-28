//! FXSound Tauri application entry point and command handlers.
//!
//! Wires the audio engine, the system audio routing (`pulse.rs`), the
//! microphone (`mic.rs`, `voice.rs`) and the saved settings to the React
//! frontend, and makes sure the system's own audio routing comes back however
//! the app exits.
//!
//! ## The window is optional (#518)
//!
//! Audio is processed by the backend alone; the window is only a control
//! panel. Closing it can leave FXSound running in the background, and
//! `--background` starts without it. The window is then destroyed, not
//! hidden: that ends its WebKit web process, which drew the visualizer and
//! was most of FXSound's CPU and power use. Opening FXSound again from the
//! tray or the app menu builds a fresh window, which reads its state back
//! from the backend.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WebviewWindowBuilder};
use tauri_plugin_dialog::DialogExt as _;

mod audio;
mod autostart;
mod graphics;
mod instance;
mod mic;
mod pulse;
mod settings;
mod tray;
mod voice;

use audio::{AudioEngine, EFFECT_NAMES};
use pulse::{AudioService, RoutingStatus};
use settings::{CustomPreset, Settings, SettingsStore, Theme};

/// The window's label in `tauri.conf.json`.
const MAIN_WINDOW: &str = "main";

/// Shared application state behind the Tauri commands.
struct AppState {
    engine: Arc<Mutex<AudioEngine>>,
    /// The engine's spectrum, read without locking the engine: the audio
    /// thread holds that lock while it processes every block.
    spectrum: Arc<Mutex<Vec<f32>>>,
    /// Tells the engine the spectrum is being read (see `AudioEngine`).
    spectrum_reads: Arc<std::sync::atomic::AtomicU32>,
    audio: AudioService,
    settings: Arc<SettingsStore>,
    tray: OnceLock<tray::Tray>,
    /// How many times GTK has painted the window, and whether that count
    /// works here. See [`get_visualizer_data`].
    paints: Arc<AtomicU64>,
    paints_counted: Arc<AtomicBool>,
    /// The microphone service, while the microphone is switched on.
    mic: Mutex<Option<mic::MicService>>,
    /// One still switching off, or removing a crash's leftovers; a new one
    /// starts only after it is done (`sync_mic`).
    mic_stopping: Mutex<Option<Arc<mic::MicService>>>,
    /// The last switch-off couldn't give the system its microphone back,
    /// also if that came out only after the command returned. Shown until
    /// the microphone is switched on again or a later stop goes cleanly.
    mic_problem: Mutex<Option<&'static str>>,
    /// Its meters, read by the window without touching the audio thread.
    voice_levels: Arc<voice::VoiceLevels>,
    /// "Hear yourself": deliberately not saved, so it never starts by itself.
    mic_monitor: AtomicBool,
    /// How this launch draws the window (`graphics.rs`).
    graphics: graphics::Choice,
    config_dir: Option<std::path::PathBuf>,
}

impl AppState {
    fn engine(&self) -> MutexGuard<'_, AudioEngine> {
        self.engine.lock().unwrap_or_else(|e| e.into_inner())
    }
}

// ── Tauri Commands ──
// These functions are callable from the frontend via `invoke("command_name", { args })`.
// None of them talks to the audio server: synchronous commands run on the GTK
// main thread, and a blocking audio-server query there froze the window (#510).

/// Set the gain (in dB) for a single EQ band.
#[tauri::command]
fn set_eq_band(state: State<AppState>, band: usize, gain: f32) -> Result<(), String> {
    if band >= 10 {
        return Err("Invalid EQ band".to_string());
    }
    if !gain.is_finite() {
        return Err("Invalid gain value".to_string());
    }
    let gain = gain.clamp(-12.0, 12.0);
    state.engine().set_eq_band(band, gain);
    state.settings.update(|s| {
        s.eq[band] = gain;
        s.preset = "Custom".into();
    });
    Ok(())
}

/// Set the intensity (0–100) for a named audio effect.
#[tauri::command]
fn set_effect(state: State<AppState>, effect: String, value: f32) -> Result<(), String> {
    if !value.is_finite() {
        return Err("Invalid effect value".to_string());
    }
    // Validate effect name against an allowlist to prevent memory exhaustion (DoS)
    if !EFFECT_NAMES.contains(&effect.as_str()) {
        return Err("Invalid effect name".to_string());
    }
    let value = value.clamp(0.0, 100.0);
    state.engine().set_effect(&effect, value);
    state.settings.update(|s| {
        s.effects.set(&effect, value);
        s.preset = "Custom".into();
    });
    Ok(())
}

#[derive(serde::Deserialize, Default)]
pub struct PresetEffects {
    fidelity: Option<f32>,
    ambiance: Option<f32>,
    dynamic: Option<f32>,
    surround: Option<f32>,
    bass: Option<f32>,
}

/// Apply a full preset state (EQ bands + effects) in one batch to avoid IPC overhead.
#[tauri::command]
fn apply_preset_state(
    state: State<AppState>,
    eq_bands: [f32; 10],
    effects: PresetEffects,
    preset: Option<String>,
) -> Result<(), String> {
    let eq = eq_bands.map(|g| {
        if g.is_finite() {
            g.clamp(-12.0, 12.0)
        } else {
            0.0
        }
    });
    let effects = [
        ("fidelity", effects.fidelity),
        ("ambiance", effects.ambiance),
        ("dynamic", effects.dynamic),
        ("surround", effects.surround),
        ("bass", effects.bass),
    ]
    .map(|(name, value)| {
        (
            name,
            value.filter(|v| v.is_finite()).map(|v| v.clamp(0.0, 100.0)),
        )
    });

    {
        let mut engine = state.engine();
        for (band, &gain) in eq.iter().enumerate() {
            engine.set_eq_band(band, gain);
        }
        for (name, value) in effects {
            if let Some(value) = value {
                engine.set_effect(name, value);
            }
        }
    }

    let preset = settings::clean_preset(preset);
    state.settings.update(|s| {
        s.eq = eq;
        for (name, value) in effects {
            if let Some(value) = value {
                s.effects.set(name, value);
            }
        }
        s.preset = preset;
    });
    Ok(())
}

/// Toggle processing. Off is a bypass: audio still plays, unprocessed.
#[tauri::command]
fn set_power(app: AppHandle, enabled: bool) -> Result<(), String> {
    apply_power(&app, enabled);
    Ok(())
}

/// Set the power state from the window or the tray, and keep both showing it.
fn apply_power(app: &AppHandle, enabled: bool) {
    let state = app.state::<AppState>();
    state.engine().set_power(enabled);
    state.settings.update(|s| s.powered = enabled);
    if let Some(tray) = state.tray.get() {
        tray.set_power(enabled);
    }
    let _ = app.emit("power-changed", enabled);
}

/// The saved settings, or `None` on first launch.
#[tauri::command]
fn get_settings(state: State<AppState>) -> Option<Settings> {
    state.settings.get()
}

/// Where audio is going and which devices it could go to.
#[tauri::command]
fn get_audio_status(state: State<AppState>) -> RoutingStatus {
    state.audio.status()
}

/// Play to a specific output device, or let FXSound choose when `sink` is
/// `None` or empty.
#[tauri::command]
fn set_output_device(state: State<AppState>, sink: Option<String>) -> Result<(), String> {
    let sink = sink.filter(|s| !s.is_empty());
    state.settings.update(|s| s.output_device = sink.clone());
    state.audio.set_output(sink);
    Ok(())
}

#[derive(serde::Serialize)]
struct Spectrum {
    /// FFT magnitudes for the 64 visualizer bands.
    bars: Vec<f32>,
    /// How many times GTK has painted the window, or `None` where that is
    /// not counted.
    ///
    /// On Wayland an app is never told that its window was minimized, so the
    /// web page stays "visible" and kept drawing the visualizer at full rate
    /// (#518). The compositor does stop sending a hidden window frame
    /// callbacks, though, so GTK stops painting it. The visualizer compares
    /// this count with its own drawing and pauses when its frames are no
    /// longer reaching the screen.
    paints: Option<u64>,
}

/// The current spectrum for the visualizer.
#[tauri::command]
fn get_visualizer_data(state: State<AppState>) -> Spectrum {
    state.spectrum_reads.fetch_add(1, Ordering::Relaxed);
    Spectrum {
        bars: state
            .spectrum
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone(),
        paints: state
            .paints_counted
            .load(Ordering::Relaxed)
            .then(|| state.paints.load(Ordering::Relaxed)),
    }
}

/// Options shown in the window's Settings tab.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct AppOptions {
    visualizer: bool,
    /// Whether closing the window leaves FXSound running.
    run_in_background: bool,
    /// Whether a tray icon is shown, i.e. a way back to a closed window
    /// other than opening FXSound from the app menu.
    tray: bool,
    autostart: bool,
    /// The GPU rendering option as saved; it applies from the next launch.
    gpu: bool,
    /// Whether this launch draws on the GPU.
    gpu_in_use: bool,
    /// The option was turned off because the last GPU window never drew.
    gpu_failed: bool,
    /// LIBGL_ALWAYS_SOFTWARE is set, so the option has no effect.
    gpu_env: bool,
}

// ── Microphone ──
//
// The service starts and stops with the "Process my microphone" switch,
// which only `set_mic_enabled` changes. Starting never blocks; stopping waits
// for the audio server to give the system its microphone back, so that
// command is async (off the GTK thread).

/// Shown when switching the microphone on or off didn't fully work. The
/// window translates them (`msg.micRestore`, `msg.micStopping` in i18n.js).
const MIC_RESTORE_FAILED: &str =
    "Couldn't give the system its microphone back. Choose one in your sound settings.";
const MIC_STILL_STOPPING: &str = "The microphone is still switching off. Try again in a moment.";

/// What the Microphone tab shows.
#[derive(serde::Serialize)]
struct MicView {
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
fn sync_mic(app: &AppHandle, wait: Duration) -> Option<&'static str> {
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
/// slot stays visible meanwhile (`sync_mic` won't start another), but isn't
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
fn get_mic(state: State<AppState>) -> MicView {
    // A stop that finished since: show how it went.
    finish_stopping(&state, Duration::ZERO);
    mic_view(&state)
}

#[tauri::command]
async fn set_mic_enabled(app: AppHandle, enabled: bool) -> MicView {
    let state = app.state::<AppState>();
    state.settings.update(|s| s.mic.enabled = enabled);
    // If it couldn't start, sync_mic has switched it back off.
    let problem = sync_mic(&app, Duration::from_secs(3));
    let view = mic_view(&state);
    MicView {
        problem: problem.or(view.problem),
        ..view
    }
}

#[tauri::command]
fn set_mic_mode(app: AppHandle, mode: voice::NoiseMode) -> MicView {
    let state = app.state::<AppState>();
    state.settings.update(|s| s.mic.mode = mode);
    sync_mic(&app, Duration::ZERO);
    mic_view(&state)
}

#[tauri::command]
fn set_mic_auto_gain(app: AppHandle, enabled: bool) -> MicView {
    let state = app.state::<AppState>();
    state.settings.update(|s| s.mic.auto_gain = enabled);
    sync_mic(&app, Duration::ZERO);
    mic_view(&state)
}

#[tauri::command]
fn set_mic_monitor(app: AppHandle, enabled: bool) -> MicView {
    let state = app.state::<AppState>();
    state.mic_monitor.store(enabled, Ordering::Relaxed);
    sync_mic(&app, Duration::ZERO);
    mic_view(&state)
}

#[tauri::command]
fn set_mic_input(state: State<AppState>, source: Option<String>) {
    let source = source.filter(|s| !s.is_empty());
    state.settings.update(|s| s.mic.input = source.clone());
    if let Some(service) = state.mic.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        service.set_input(source);
    }
}

#[derive(serde::Serialize)]
struct MicLevels {
    input: f32,
    output: f32,
    voice: f32,
}

/// The meters. Cheap: three atomics, no audio-server request.
#[tauri::command]
fn get_mic_levels(state: State<AppState>) -> MicLevels {
    let (input, output, voice) = state.voice_levels.read();
    MicLevels {
        input,
        output,
        voice,
    }
}

/// Async so that the D-Bus and file checks stay off the GTK main thread.
#[tauri::command]
async fn get_app_options(app: AppHandle) -> AppOptions {
    let state = app.state::<AppState>();
    let settings = state.settings.get().unwrap_or_default();
    let tray = tray_shown(&state);
    AppOptions {
        visualizer: settings.visualizer,
        run_in_background: settings.run_in_background.unwrap_or(tray),
        tray,
        autostart: autostart::is_enabled(),
        gpu: settings.gpu_rendering,
        gpu_in_use: state.graphics.gpu,
        gpu_failed: state.graphics.previous_launch_failed && !settings.gpu_rendering,
        gpu_env: state.graphics.env_override,
    }
}

/// Turn GPU rendering on or off for the next launch.
#[tauri::command]
fn set_gpu_rendering(state: State<AppState>, enabled: bool) {
    state.settings.update(|s| s.gpu_rendering = enabled);
}

/// The page is up and drawing: a window on the GPU works here.
#[tauri::command]
fn ui_ready(state: State<AppState>) {
    graphics::ready(state.config_dir.as_deref());
}

#[tauri::command]
fn set_visualizer(state: State<AppState>, enabled: bool) {
    state.settings.update(|s| s.visualizer = enabled);
}

#[tauri::command]
fn set_run_in_background(state: State<AppState>, enabled: bool) {
    state
        .settings
        .update(|s| s.run_in_background = Some(enabled));
}

/// Switch between the dark and the light theme. The page changes its own
/// colours; this remembers the choice and brings GTK's parts in line.
#[tauri::command]
fn set_theme(state: State<AppState>, theme: Theme) {
    state.settings.update(|s| s.theme = Some(theme));
    #[cfg(target_os = "linux")]
    apply_gtk_theme(theme);
}

/// Switch the interface language; the tray menu follows at once.
#[tauri::command]
fn set_language(state: State<AppState>, language: String) -> Result<(), String> {
    if !tray::is_language(&language) {
        return Err("Unknown language".into());
    }
    state.settings.update(|s| s.language = language.clone());
    if let Some(tray) = state.tray.get() {
        tray.set_language(&language);
    }
    Ok(())
}

/// Turn starting at login on or off; returns the resulting state.
#[tauri::command]
async fn set_autostart(enabled: bool) -> Result<bool, String> {
    autostart::set_enabled(enabled)?;
    Ok(autostart::is_enabled())
}

// ── Configuration files ──

/// Text the window passes for a file dialog (title, file type name), in the
/// interface language. Only shown to the user; kept short and printable.
fn dialog_text(text: String, fallback: &str) -> String {
    if text.is_empty() || text.chars().count() > 100 || text.chars().any(char::is_control) {
        fallback.into()
    } else {
        text
    }
}

/// Ask where to save, then write the configuration there. `Ok(false)` means
/// the dialog was cancelled. The path is picked here, never sent by the page.
#[tauri::command]
async fn export_settings(app: AppHandle, title: String, filter: String) -> Result<bool, String> {
    let Some(path) = app
        .dialog()
        .file()
        .set_title(dialog_text(title, "Export configuration"))
        .add_filter(dialog_text(filter, "FXSound configuration"), &["json"])
        .set_file_name("fxsound-config.json")
        .blocking_save_file()
    else {
        return Ok(false);
    };
    let path = settings::export_path(path.into_path().map_err(|e| e.to_string())?);
    let state = app.state::<AppState>();
    let text = settings::export_json(&state.settings.get().unwrap_or_default());
    settings::write_export(&path, &text).map_err(|e| e.to_string())?;
    log::info!("Exported the configuration to {}", path.display());
    Ok(true)
}

// ── Your presets ──
//
// Saved and imported presets live in the settings (`custom_presets`). Each
// command returns the settings, so the window can show the list and the
// preset in use as the backend now has them.

/// Save the current EQ and effects under `name`, replacing a preset of the
/// same name, and make it the preset in use.
#[tauri::command]
fn save_preset(state: State<AppState>, name: String) -> Result<Settings, String> {
    let mut outcome = Err(settings::ERR_PRESET_NAME.to_string());
    state.settings.update(|s| {
        let preset = CustomPreset {
            name: name.clone(),
            eq: s.eq,
            effects: s.effects.clone(),
        };
        outcome = settings::upsert_preset(&mut s.custom_presets, preset).map(|()| {
            s.preset = name.trim().to_string();
            s.clone()
        });
    });
    outcome
}

/// Forget a saved preset. The sound doesn't change; if it was the preset in
/// use, the controls show "Custom".
#[tauri::command]
fn delete_preset(state: State<AppState>, name: String) -> Settings {
    let mut after = Settings::default();
    state.settings.update(|s| {
        s.custom_presets.retain(|p| p.name != name);
        if s.preset == name {
            s.preset = "Custom".into();
        }
        after = s.clone();
    });
    after
}

/// Ask for a preset file, add it to the saved presets and apply it. Returns
/// the new settings, or `None` if the dialog was cancelled.
#[tauri::command]
async fn import_preset(
    app: AppHandle,
    title: String,
    filter: String,
) -> Result<Option<Settings>, String> {
    let Some(path) = app
        .dialog()
        .file()
        .set_title(dialog_text(title, "Import a preset"))
        .add_filter(dialog_text(filter, "FXSound preset"), &["json"])
        .blocking_pick_file()
    else {
        return Ok(None);
    };
    let path = path.into_path().map_err(|e| e.to_string())?;
    let size = std::fs::metadata(&path).map_err(|e| e.to_string())?.len();
    if size > settings::MAX_PRESET_BYTES {
        return Err(settings::ERR_NOT_PRESET.into());
    }
    let text = std::fs::read_to_string(&path).map_err(|_| settings::ERR_NOT_PRESET.to_string())?;
    let mut preset = settings::read_preset(&text)?;

    let state = app.state::<AppState>();
    let mut outcome = Err(settings::ERR_TOO_MANY_PRESETS.to_string());
    state.settings.update(|s| {
        preset.name = settings::name_for_import(&s.custom_presets, &preset);
        outcome = settings::upsert_preset(&mut s.custom_presets, preset.clone()).map(|()| {
            s.preset = preset.name.clone();
            s.eq = preset.eq;
            s.effects = preset.effects.clone();
            s.clone()
        });
    });
    let settings = outcome?;
    {
        let mut engine = state.engine();
        for (band, &gain) in preset.eq.iter().enumerate() {
            engine.set_eq_band(band, gain);
        }
        for (name, value) in preset.effects.iter() {
            engine.set_effect(name, value);
        }
    }
    log::info!(
        "Imported the preset \"{}\" from {}",
        preset.name,
        path.display()
    );
    Ok(Some(settings))
}

/// Ask where to save, then write the sound in use as a preset file that
/// another FXSound, or the website's EQ Lab, can open. `Ok(false)` means the
/// dialog was cancelled.
#[tauri::command]
async fn export_preset(app: AppHandle, title: String, filter: String) -> Result<bool, String> {
    let state = app.state::<AppState>();
    let current = state.settings.get().unwrap_or_default();
    let name = if current.preset == "Custom" {
        "My preset".to_string()
    } else {
        current.preset.clone()
    };
    let preset = CustomPreset {
        name,
        eq: current.eq,
        effects: current.effects,
    };
    let Some(path) = app
        .dialog()
        .file()
        .set_title(dialog_text(title, "Export this preset"))
        .add_filter(dialog_text(filter, "FXSound preset"), &["json"])
        .set_file_name(settings::preset_file_name(&preset.name))
        .blocking_save_file()
    else {
        return Ok(false);
    };
    let path = settings::export_path(path.into_path().map_err(|e| e.to_string())?);
    settings::write_export(&path, &settings::preset_json(&preset)).map_err(|e| e.to_string())?;
    log::info!(
        "Exported the preset \"{}\" to {}",
        preset.name,
        path.display()
    );
    Ok(true)
}

/// Ask for a configuration file and make it the current one. Returns the new
/// settings, or `None` if the dialog was cancelled. The output device in use
/// is kept: it belongs to this machine, not to the file.
#[tauri::command]
async fn import_settings(
    app: AppHandle,
    title: String,
    filter: String,
) -> Result<Option<Settings>, String> {
    let Some(path) = app
        .dialog()
        .file()
        .set_title(dialog_text(title, "Import configuration"))
        .add_filter(dialog_text(filter, "FXSound configuration"), &["json"])
        .blocking_pick_file()
    else {
        return Ok(None);
    };
    let path = path.into_path().map_err(|e| e.to_string())?;
    let size = std::fs::metadata(&path).map_err(|e| e.to_string())?.len();
    if size > settings::MAX_CONFIG_BYTES {
        return Err(settings::ERR_NOT_CONFIG.into());
    }
    let text = std::fs::read_to_string(&path).map_err(|_| settings::ERR_NOT_CONFIG.to_string())?;
    let imported = settings::import_json(&text)?;
    let has_mic = settings::has_mic_settings(&text);

    let state = app.state::<AppState>();
    {
        let mut engine = state.engine();
        for (band, &gain) in imported.eq.iter().enumerate() {
            engine.set_eq_band(band, gain);
        }
        for (name, value) in imported.effects.iter() {
            engine.set_effect(name, value);
        }
    }
    // Applied over the current settings inside one update, so a device
    // change reported meanwhile can't be overwritten by an older one.
    let mut imported = imported;
    state.settings.update(|s| {
        *s = settings::apply_import(s, imported.clone(), has_mic);
        imported = s.clone();
    });
    sync_mic(&app, Duration::ZERO);
    #[cfg(target_os = "linux")]
    {
        // Read when it runs: the switch may have been used in between.
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            apply_gtk_theme(current_theme(&handle.state::<AppState>()));
        });
    }
    // Power and language also show in the tray menu.
    apply_power(&app, imported.powered);
    if let Some(tray) = state.tray.get() {
        tray.set_language(&imported.language);
    }
    log::info!("Imported the configuration from {}", path.display());
    Ok(Some(imported))
}

/// Stop processing, restore the system's output and exit.
#[tauri::command]
fn quit(app: AppHandle) {
    app.exit(0);
}

// ── Window & background ──

/// A tray icon exists and a panel is there to show it.
fn tray_shown(state: &AppState) -> bool {
    state.tray.get().is_some() && tray::host_running()
}

/// Whether closing the window should leave FXSound running. Until the user
/// chooses, that is the case wherever the tray icon can bring it back.
fn keeps_running_when_closed(state: &AppState) -> bool {
    state
        .settings
        .get()
        .and_then(|s| s.run_in_background)
        .unwrap_or_else(|| tray_shown(state))
}

/// Bring the window forward, building it again if it was closed. Must run on
/// the main thread.
fn show_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        return;
    }
    let Some(config) = app
        .config()
        .app
        .windows
        .iter()
        .find(|w| w.label == MAIN_WINDOW)
    else {
        log::error!("No window named {MAIN_WINDOW} in tauri.conf.json");
        return;
    };
    // If the GPU cannot draw this window, FXSound may not survive to say so:
    // leave a note for the next launch (cleared by `ui_ready`).
    let state = app.state::<AppState>();
    graphics::arm(state.graphics, state.config_dir.as_deref());
    let theme = current_theme(&state);
    #[cfg(target_os = "linux")]
    apply_gtk_theme(theme);
    // Set before the page draws: the settings only reach it a moment later,
    // and until then a light window would flash dark.
    let page_theme = match theme {
        Theme::Dark => "document.documentElement.dataset.theme = 'dark'",
        Theme::Light => "document.documentElement.dataset.theme = 'light'",
    };
    match WebviewWindowBuilder::from_config(app, config)
        .and_then(|b| b.initialization_script(page_theme).build())
    {
        Ok(window) => {
            #[cfg(target_os = "linux")]
            {
                count_paints(app, &window);
                if state.graphics.gpu {
                    watch_web_process(&window);
                }
            }
            let _ = window.set_focus();
        }
        Err(e) => log::error!("Could not open the window: {e}"),
    }
}

/// The saved theme; dark until the user chooses.
fn current_theme(state: &AppState) -> Theme {
    state
        .settings
        .get()
        .and_then(|s| s.theme)
        .unwrap_or_default()
}

/// Give the parts of the window that GTK draws, not the page, the same theme:
/// the title bar (on Wayland) and the lists that the selectors open. Must run
/// on the main thread.
#[cfg(target_os = "linux")]
fn apply_gtk_theme(theme: Theme) {
    use gtk::prelude::*;
    /// The desktop's dark theme, while its light sibling stands in for it.
    static REPLACED: Mutex<Option<String>> = Mutex::new(None);
    let Some(gtk_settings) = gtk::Settings::default() else {
        return;
    };
    let mut replaced = REPLACED.lock().unwrap_or_else(|e| e.into_inner());
    gtk_settings.set_gtk_application_prefer_dark_theme(theme == Theme::Dark);
    match theme {
        // A dark desktop theme such as Yaru-dark has no light variant of its
        // own: that is Yaru.
        Theme::Light => {
            let name = gtk_settings.gtk_theme_name().unwrap_or_default();
            if let Some(light) = ["-dark", "-Dark"]
                .iter()
                .find_map(|suffix| name.strip_suffix(suffix))
            {
                gtk_settings.set_gtk_theme_name(Some(light));
                *replaced = Some(name.to_string());
            }
        }
        // Not every such sibling has a dark variant, so bring the theme back.
        Theme::Dark => {
            if let Some(name) = replaced.take() {
                gtk_settings.set_gtk_theme_name(Some(&name));
            }
        }
    }
}

/// Count GTK's paints of the window, for [`get_visualizer_data`].
#[cfg(target_os = "linux")]
fn count_paints(app: &AppHandle, window: &tauri::WebviewWindow) {
    use gtk::prelude::*;
    let state = app.state::<AppState>();
    match window.gtk_window() {
        Ok(gtk_window) => {
            let paints = Arc::clone(&state.paints);
            gtk_window.connect_draw(move |_, _| {
                paints.fetch_add(1, Ordering::Relaxed);
                gtk::glib::Propagation::Proceed
            });
            state.paints_counted.store(true, Ordering::Relaxed);
        }
        Err(e) => log::warn!("Cannot count the window's paints: {e}"),
    }
}

/// Tell the GPU guard if WebKit's web process for the window ends: the window
/// then stays blank, and FXSound keeps running.
#[cfg(target_os = "linux")]
fn watch_web_process(window: &tauri::WebviewWindow) {
    let watched = window.with_webview(|webview| {
        use webkit2gtk::WebViewExt;
        webview.inner().connect_web_process_terminated(|_, reason| {
            log::warn!("The window's web process ended: {reason:?}");
            graphics::web_process_died();
        });
    });
    if let Err(e) = watched {
        log::warn!("Cannot watch the window's web process: {e}");
    }
}

fn on_tray_action(app: &AppHandle, action: tray::Action) {
    match action {
        tray::Action::ShowWindow => show_window(app),
        tray::Action::SetPower(enabled) => apply_power(app, enabled),
        tray::Action::Quit => app.exit(0),
    }
}

// ── App Initialization ──

/// Exit cleanly on SIGTERM, SIGINT and SIGHUP (logout, Ctrl+C, `kill`), so the
/// FXSound device is removed and the system's own output restored. A second
/// signal, or a shutdown that hangs, exits immediately.
fn exit_on_signals(handle: tauri::AppHandle) {
    use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
    let mut signals = match signal_hook::iterator::Signals::new([SIGTERM, SIGINT, SIGHUP]) {
        Ok(signals) => signals,
        Err(e) => {
            log::warn!("Could not install signal handlers: {e}");
            return;
        }
    };
    let spawned = std::thread::Builder::new()
        .name("fxsound-signals".into())
        .spawn(move || {
            let mut signals = signals.forever();
            if let Some(signal) = signals.next() {
                log::info!("Received signal {signal}; restoring audio routing and exiting");
                handle.exit(0);
                std::thread::spawn(|| {
                    std::thread::sleep(Duration::from_secs(5));
                    std::process::exit(1);
                });
            }
            if signals.next().is_some() {
                std::process::exit(1);
            }
        });
    if let Err(e) = spawned {
        log::warn!("Could not start the signal handler: {e}");
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Software rendering unless GPU rendering is turned on in Settings, and
    // back to software if a GPU window ever failed to start (see graphics.rs).
    // WebKitGTK's GPU path aborts at startup on some systems (newer
    // Mesa/Wayland, NVIDIA drivers, VMs) with "Could not create default EGL
    // display: EGL_BAD_PARAMETER", or wedges after the first paint.
    let config_dir = graphics::config_dir();
    let graphics = graphics::apply(config_dir.as_deref());

    // Started at login: process audio, but open no window.
    let background = std::env::args()
        .skip(1)
        .any(|arg| arg == autostart::BACKGROUND_FLAG);

    let instance = match instance::acquire(!background) {
        instance::Instance::Primary(primary) => {
            // This launch has read the marker (if any); clear it now that it
            // is the one instance. `show_window` writes a new one. After a
            // failed GPU launch it stays until the software window draws
            // (`ui_ready`) or FXSound quits normally: the option is only
            // turned off on disk a moment later, and if this launch died
            // before that, the next one would try the GPU again.
            if !graphics.previous_launch_failed {
                graphics::disarm(config_dir.as_deref());
            }
            Arc::new(Mutex::new(Some(primary)))
        }
        instance::Instance::Secondary => {
            if !background {
                println!("FXSound is already running; bringing its window to the front.");
            }
            return;
        }
    };
    let instance_for_setup = Arc::clone(&instance);

    let app = tauri::Builder::default()
        // Logs go to stdout and to the app's log directory
        // (~/.local/share/com.fxsound.linux/logs), so bug reports can include them.
        .plugin(
            tauri_plugin_log::Builder::new()
                .level(if cfg!(debug_assertions) {
                    log::LevelFilter::Debug
                } else {
                    log::LevelFilter::Info
                })
                .max_file_size(512 * 1024)
                .rotation_strategy(tauri_plugin_log::RotationStrategy::KeepOne)
                .build(),
        )
        // Native file dialogs for exporting and importing the configuration,
        // used from Rust only (the page never sees or chooses a path).
        .plugin(tauri_plugin_dialog::init())
        .setup(move |app| {
            let app_config_dir = app.path().app_config_dir().ok();
            if app_config_dir != config_dir {
                log::warn!(
                    "Config directory mismatch: {app_config_dir:?} (Tauri) vs {config_dir:?}; \
                     the GPU option and its guard may not apply"
                );
            }
            let config_file = app_config_dir.map(|dir| dir.join("settings.json"));
            let settings = Arc::new(SettingsStore::open(config_file));
            if graphics.previous_launch_failed {
                log::warn!("The last window drawn on the GPU never started; back to software");
                settings.update(|s| s.gpu_rendering = false);
            }
            log::info!(
                "Drawing the window {}{}",
                if graphics.gpu {
                    "on the GPU"
                } else {
                    "in software"
                },
                if graphics.env_override {
                    " (LIBGL_ALWAYS_SOFTWARE)"
                } else {
                    ""
                }
            );

            // Apply the saved state before any audio flows, so there is no
            // moment of wrong processing at launch.
            let engine = Arc::new(Mutex::new(AudioEngine::new()));
            let saved = settings.get();
            if let Some(saved) = &saved {
                let mut engine = engine.lock().unwrap_or_else(|e| e.into_inner());
                for (band, &gain) in saved.eq.iter().enumerate() {
                    engine.set_eq_band(band, gain);
                }
                for (name, value) in saved.effects.iter() {
                    engine.set_effect(name, value);
                }
                engine.set_power(saved.powered);
            }

            // Before any routing: a signal that came while the window was
            // still being built used to end FXSound on the spot, and left its
            // device behind as the default output, with nothing playing it.
            exit_on_signals(app.handle().clone());

            let handle = app.handle().clone();
            let store = Arc::clone(&settings);
            let audio = AudioService::start(
                Arc::clone(&engine),
                saved.as_ref().and_then(|s| s.output_device.clone()),
                move |status| {
                    // A device picked in the system sound settings is followed
                    // and remembered just like one picked in FXSound.
                    if status.preferred.is_some() {
                        store.update(|s| s.output_device = status.preferred.clone());
                    }
                    let _ = handle.emit("audio-status", status);
                },
            );

            let (spectrum, spectrum_reads) = {
                let e = engine.lock().unwrap_or_else(|e| e.into_inner());
                (Arc::clone(&e.fft_data), Arc::clone(&e.spectrum_reads))
            };
            let powered = saved.as_ref().is_none_or(|s| s.powered);
            let language = saved
                .as_ref()
                .map_or_else(|| "en".to_string(), |s| s.language.clone());
            app.manage(AppState {
                engine,
                spectrum,
                spectrum_reads,
                audio,
                settings,
                tray: OnceLock::new(),
                paints: Arc::new(AtomicU64::new(0)),
                paints_counted: Arc::new(AtomicBool::new(false)),
                mic: Mutex::new(None),
                mic_stopping: Mutex::new(None),
                mic_problem: Mutex::new(None),
                voice_levels: Arc::new(voice::VoiceLevels::default()),
                mic_monitor: AtomicBool::new(false),
                graphics,
                config_dir: config_dir.clone(),
            });
            // The microphone comes back on if it was on last time (and then
            // removes a crash's leftovers itself); if it is off, a crash's
            // leftover FXSound Microphone is removed on its own.
            if !saved.as_ref().is_some_and(|s| s.mic.enabled) {
                *app.state::<AppState>()
                    .mic_stopping
                    .lock()
                    .unwrap_or_else(|e| e.into_inner()) =
                    mic::MicService::remove_leftovers().map(Arc::new);
            }
            sync_mic(app.handle(), Duration::ZERO);

            if let Some(tray) = tray::Tray::create(app.handle(), powered, &language, on_tray_action)
            {
                let _ = app.state::<AppState>().tray.set(tray);
            }
            autostart::refresh();

            // A second launch brings the window forward (or back, if it was
            // closed) instead of starting a competing copy.
            let handle = app.handle().clone();
            if let Some(primary) = instance_for_setup
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .as_mut()
            {
                primary.serve(move || {
                    let app = handle.clone();
                    let _ = handle.run_on_main_thread(move || show_window(&app));
                });
            }

            if background {
                log::info!("Started in the background; open FXSound again to show the window");
            } else {
                show_window(app.handle());
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            set_eq_band,
            set_effect,
            apply_preset_state,
            set_power,
            get_settings,
            get_audio_status,
            set_output_device,
            get_visualizer_data,
            get_app_options,
            set_visualizer,
            set_theme,
            set_run_in_background,
            set_language,
            set_autostart,
            export_settings,
            import_settings,
            save_preset,
            delete_preset,
            import_preset,
            export_preset,
            get_mic,
            set_mic_enabled,
            set_mic_mode,
            set_mic_auto_gain,
            set_mic_monitor,
            set_mic_input,
            get_mic_levels,
            set_gpu_rendering,
            ui_ready,
            quit,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    app.run(move |handle, event| match event {
        RunEvent::WindowEvent {
            label,
            event: tauri::WindowEvent::Destroyed,
            ..
        } if label == MAIN_WINDOW => {
            if let Some(state) = handle.try_state::<AppState>() {
                graphics::settle(state.config_dir.as_deref());
            }
        }
        // The window was closed (`code` is `None`; quitting from the tray, the
        // Settings tab or a signal passes an exit code).
        RunEvent::ExitRequested {
            code: None, api, ..
        } => {
            if handle
                .try_state::<AppState>()
                .is_some_and(|state| keeps_running_when_closed(&state))
            {
                api.prevent_exit();
                log::info!("Window closed; FXSound keeps processing audio in the background");
            }
        }
        RunEvent::Exit => {
            if let Some(state) = handle.try_state::<AppState>() {
                // One budget for every wait, ending before the signal
                // watchdog (5 s). The microphone is asked first, to give
                // apps their real microphone back, and restores while the
                // sound output does (inputs and outputs don't touch), so
                // each can use whatever time the other leaves.
                let start = std::time::Instant::now();
                let left = || Duration::from_millis(4500).saturating_sub(start.elapsed());
                let mic = state.mic.lock().unwrap_or_else(|e| e.into_inner()).take();
                let stopping = state
                    .mic_stopping
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .take();
                for service in mic.iter().chain(stopping.as_deref()) {
                    service.shutdown(Duration::ZERO);
                }
                state.audio.shutdown(left());
                for service in mic.iter().chain(stopping.as_deref()) {
                    service.finished(left());
                }
                state.settings.flush();
                // A quit in the first seconds is not a GPU failure; a window
                // that never drew is, even if FXSound is then quit normally.
                // A crash never gets here and keeps the marker.
                graphics::settle(state.config_dir.as_deref());
            }
            instance.lock().unwrap_or_else(|e| e.into_inner()).take();
        }
        _ => {}
    });
}
