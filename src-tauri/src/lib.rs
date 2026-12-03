//! FXSound Tauri application entry point and command handlers.
//!
//! Wires the audio engine, the system audio routing (`pulse.rs`) and the saved
//! settings to the React frontend, and makes sure the system's own audio
//! routing comes back however the app exits.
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

mod audio;
mod autostart;
mod graphics;
mod instance;
mod pulse;
mod settings;
mod tray;

use audio::{AudioEngine, EFFECT_NAMES};
use pulse::{AudioService, RoutingStatus};
use settings::{Settings, SettingsStore};

/// The window's label in `tauri.conf.json`.
const MAIN_WINDOW: &str = "main";

/// Shared application state behind the Tauri commands.
struct AppState {
    engine: Arc<Mutex<AudioEngine>>,
    /// The engine's spectrum, read without locking the engine: the audio
    /// thread holds that lock while it processes every block.
    spectrum: Arc<Mutex<Vec<f32>>>,
    audio: AudioService,
    settings: Arc<SettingsStore>,
    tray: OnceLock<tray::Tray>,
    /// How many times GTK has painted the window, and whether that count
    /// works here. See [`get_visualizer_data`].
    paints: Arc<AtomicU64>,
    paints_counted: Arc<AtomicBool>,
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

    // A preset name is display text only; keep it short and printable.
    let preset = preset
        .filter(|p| !p.is_empty() && p.len() <= 64 && !p.chars().any(char::is_control))
        .unwrap_or_else(|| "Custom".into());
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
    /// FFT magnitudes for the 32 visualizer bars.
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
    graphics::disarm(state.config_dir.as_deref());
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
    match WebviewWindowBuilder::from_config(app, config).and_then(|b| b.build()) {
        Ok(window) => {
            #[cfg(target_os = "linux")]
            count_paints(app, &window);
            let _ = window.set_focus();
        }
        Err(e) => log::error!("Could not open the window: {e}"),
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
            // is the one instance. `show_window` writes a new one.
            graphics::disarm(config_dir.as_deref());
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

            let spectrum = Arc::clone(&engine.lock().unwrap_or_else(|e| e.into_inner()).fft_data);
            let powered = saved.as_ref().is_none_or(|s| s.powered);
            let language = saved
                .as_ref()
                .map_or_else(|| "en".to_string(), |s| s.language.clone());
            app.manage(AppState {
                engine,
                spectrum,
                audio,
                settings,
                tray: OnceLock::new(),
                paints: Arc::new(AtomicU64::new(0)),
                paints_counted: Arc::new(AtomicBool::new(false)),
                graphics,
                config_dir: config_dir.clone(),
            });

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

            exit_on_signals(app.handle().clone());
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
            set_run_in_background,
            set_language,
            set_autostart,
            set_gpu_rendering,
            ui_ready,
            quit,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    app.run(move |handle, event| match event {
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
                state.audio.shutdown(Duration::from_secs(3));
                state.settings.flush();
                // A normal quit, even in the first seconds, is not a GPU
                // failure. A crash never gets here and keeps the marker.
                graphics::disarm(state.config_dir.as_deref());
            }
            instance.lock().unwrap_or_else(|e| e.into_inner()).take();
        }
        _ => {}
    });
}
