//! The sound: the equalizer, the effects, power, the output device and the
//! spectrum.

use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::audio::{AudioEngine, EFFECT_NAMES};
use crate::pulse::RoutingStatus;
use crate::settings::{self, Effects, Settings};
use crate::state::AppState;

/// Load a saved sound into the engine.
pub fn load(engine: &mut AudioEngine, eq: &[f32; 10], effects: &Effects) {
    for (band, &gain) in eq.iter().enumerate() {
        engine.set_eq_band(band, gain);
    }
    for (name, value) in effects.iter() {
        engine.set_effect(name, value);
    }
}

/// Set the gain (in dB) for a single EQ band.
#[tauri::command]
pub fn set_eq_band(state: State<AppState>, band: usize, gain: f32) -> Result<(), String> {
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
pub fn set_effect(state: State<AppState>, effect: String, value: f32) -> Result<(), String> {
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
pub fn apply_preset_state(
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
pub fn set_power(app: AppHandle, enabled: bool) -> Result<(), String> {
    apply_power(&app, enabled);
    Ok(())
}

/// Set the power state from the window or the tray, and keep both showing it.
pub fn apply_power(app: &AppHandle, enabled: bool) {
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
pub fn get_settings(state: State<AppState>) -> Option<Settings> {
    state.settings.get()
}

/// Where audio is going and which devices it could go to.
#[tauri::command]
pub fn get_audio_status(state: State<AppState>) -> RoutingStatus {
    state.audio.status()
}

/// Play to a specific output device, or let Tonelynx choose when `sink` is
/// `None` or empty.
#[tauri::command]
pub fn set_output_device(state: State<AppState>, sink: Option<String>) -> Result<(), String> {
    let sink = sink.filter(|s| !s.is_empty());
    state.settings.update(|s| s.output_device = sink.clone());
    state.audio.set_output(sink);
    Ok(())
}

#[derive(serde::Serialize)]
pub struct Spectrum {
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
pub fn get_visualizer_data(state: State<AppState>) -> Spectrum {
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
