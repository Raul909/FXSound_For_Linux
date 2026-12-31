//! Tonelynx: starting up and shutting down.
//!
//! Wires the audio engine, the system audio routing (`pulse.rs`), the
//! microphone (`mic.rs`, `voice.rs`) and the saved settings to the window
//! (`window.rs`) and the commands it sends (`commands/`), and makes sure the
//! system's own audio routing comes back however the app exits.

use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, RunEvent};

mod audio;
mod autostart;
mod commands;
mod graphics;
mod instance;
mod legacy;
mod mic;
mod pulse;
mod settings;
mod state;
mod theme;
mod tray;
mod voice;
mod window;

use audio::AudioEngine;
use commands::{configuration, microphone, options, presets, sound};
use pulse::AudioService;
use settings::SettingsStore;
use state::AppState;

fn on_tray_action(app: &AppHandle, action: tray::Action) {
    match action {
        tray::Action::ShowWindow => window::show(app),
        tray::Action::SetPower(enabled) => sound::apply_power(app, enabled),
        tray::Action::Quit => app.exit(0),
    }
}

/// Exit cleanly on SIGTERM, SIGINT and SIGHUP (logout, Ctrl+C, `kill`), so the
/// Tonelynx device is removed and the system's own output restored. A second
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
        .name("tonelynx-signals".into())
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

/// Give the system its own output and microphone back, and save the settings.
fn shut_down(state: &AppState) {
    // One budget for every wait, ending before the signal watchdog (5 s). The
    // microphone is asked first, to give apps their real microphone back, and
    // restores while the sound output does (inputs and outputs don't touch),
    // so each can use whatever time the other leaves.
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
    // A quit in the first seconds is not a GPU failure; a window that never
    // drew is, even if Tonelynx is then quit normally. A crash never gets here
    // and keeps the marker.
    graphics::settle(state.config_dir.as_deref());
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let config_dir = graphics::config_dir();
    let took_over = legacy::take_over(config_dir.as_deref());

    // Software rendering unless GPU rendering is turned on in Settings, and
    // back to software if a GPU window ever failed to start (see graphics.rs).
    // WebKitGTK's GPU path aborts at startup on some systems (newer
    // Mesa/Wayland, NVIDIA drivers, VMs) with "Could not create default EGL
    // display: EGL_BAD_PARAMETER", or wedges after the first paint.
    let graphics = graphics::apply(config_dir.as_deref());

    // Started at login: process audio, but open no window.
    let background = std::env::args()
        .skip(1)
        .any(|arg| arg == autostart::BACKGROUND_FLAG);

    let instance = match instance::acquire(!background) {
        instance::Instance::Primary(primary) => {
            // This launch has read the marker (if any); clear it now that it
            // is the one instance. `window::show` writes a new one. After a
            // failed GPU launch it stays until the software window draws
            // (`ui_ready`) or Tonelynx quits normally: the option is only
            // turned off on disk a moment later, and if this launch died
            // before that, the next one would try the GPU again.
            if !graphics.previous_launch_failed {
                graphics::disarm(config_dir.as_deref());
            }
            Arc::new(Mutex::new(Some(primary)))
        }
        instance::Instance::Secondary => {
            if !background {
                println!("Tonelynx is already running; bringing its window to the front.");
            }
            return;
        }
    };
    let instance_for_setup = Arc::clone(&instance);

    let app = tauri::Builder::default()
        // Logs go to stdout and to the app's log directory
        // (~/.local/share/io.github.raul909.tonelynx/logs), so bug reports can include them.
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
            if took_over {
                log::info!("First start under the new name: took over the old app's settings");
            }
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
                sound::load(&mut engine, &saved.eq, &saved.effects);
                engine.set_power(saved.powered);
            }

            // Before any routing: a signal that came while the window was
            // still being built used to end Tonelynx on the spot, and left its
            // device behind as the default output, with nothing playing it.
            exit_on_signals(app.handle().clone());

            let handle = app.handle().clone();
            let store = Arc::clone(&settings);
            let audio = AudioService::start(
                Arc::clone(&engine),
                saved.as_ref().and_then(|s| s.output_device.clone()),
                move |status| {
                    // A device picked in the system sound settings is followed
                    // and remembered just like one picked in Tonelynx.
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
            // leftover Tonelynx Microphone is removed on its own.
            if !saved.as_ref().is_some_and(|s| s.mic.enabled) {
                *app.state::<AppState>()
                    .mic_stopping
                    .lock()
                    .unwrap_or_else(|e| e.into_inner()) =
                    mic::MicService::remove_leftovers().map(Arc::new);
            }
            microphone::sync(app.handle(), Duration::ZERO);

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
                    let _ = handle.run_on_main_thread(move || window::show(&app));
                });
            }

            if background {
                log::info!("Started in the background; open Tonelynx again to show the window");
            } else {
                window::show(app.handle());
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            sound::set_eq_band,
            sound::set_effect,
            sound::apply_preset_state,
            sound::set_power,
            sound::get_settings,
            sound::get_audio_status,
            sound::set_output_device,
            sound::get_visualizer_data,
            presets::save_preset,
            presets::delete_preset,
            presets::import_preset,
            presets::export_preset,
            configuration::export_settings,
            configuration::import_settings,
            microphone::get_mic,
            microphone::set_mic_enabled,
            microphone::set_mic_mode,
            microphone::set_mic_auto_gain,
            microphone::set_mic_monitor,
            microphone::set_mic_input,
            microphone::get_mic_levels,
            options::get_app_options,
            options::set_gpu_rendering,
            options::ui_ready,
            options::set_visualizer,
            options::set_run_in_background,
            options::set_theme,
            options::set_language,
            options::set_autostart,
            options::quit,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    app.run(move |handle, event| match event {
        RunEvent::WindowEvent {
            label,
            event: tauri::WindowEvent::Destroyed,
            ..
        } if label == window::MAIN_WINDOW => {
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
                .is_some_and(|state| window::keeps_running_when_closed(&state))
            {
                api.prevent_exit();
                log::info!("Window closed; Tonelynx keeps processing audio in the background");
            }
        }
        RunEvent::Exit => {
            if let Some(state) = handle.try_state::<AppState>() {
                shut_down(&state);
            }
            instance.lock().unwrap_or_else(|e| e.into_inner()).take();
        }
        _ => {}
    });
}
