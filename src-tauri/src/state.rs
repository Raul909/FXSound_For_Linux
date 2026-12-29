//! What the running app shares between its commands, its window and its
//! start-up and shutdown.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use crate::audio::AudioEngine;
use crate::pulse::AudioService;
use crate::settings::SettingsStore;
use crate::{graphics, mic, tray, voice};

/// Shared application state behind the Tauri commands.
pub struct AppState {
    pub engine: Arc<Mutex<AudioEngine>>,
    /// The engine's spectrum, read without locking the engine: the audio
    /// thread holds that lock while it processes every block.
    pub spectrum: Arc<Mutex<Vec<f32>>>,
    /// Tells the engine the spectrum is being read (see `AudioEngine`).
    pub spectrum_reads: Arc<AtomicU32>,
    pub audio: AudioService,
    pub settings: Arc<SettingsStore>,
    pub tray: OnceLock<tray::Tray>,
    /// How many times GTK has painted the window, and whether that count
    /// works here. See `commands::sound::get_visualizer_data`.
    pub paints: Arc<AtomicU64>,
    pub paints_counted: Arc<AtomicBool>,
    /// The microphone service, while the microphone is switched on.
    pub mic: Mutex<Option<mic::MicService>>,
    /// One still switching off, or removing a crash's leftovers; a new one
    /// starts only after it is done (`commands::microphone::sync`).
    pub mic_stopping: Mutex<Option<Arc<mic::MicService>>>,
    /// The last switch-off couldn't give the system its microphone back,
    /// also if that came out only after the command returned. Shown until
    /// the microphone is switched on again or a later stop goes cleanly.
    pub mic_problem: Mutex<Option<&'static str>>,
    /// Its meters, read by the window without touching the audio thread.
    pub voice_levels: Arc<voice::VoiceLevels>,
    /// "Hear yourself": deliberately not saved, so it never starts by itself.
    pub mic_monitor: AtomicBool,
    /// How this launch draws the window (`graphics.rs`).
    pub graphics: graphics::Choice,
    pub config_dir: Option<std::path::PathBuf>,
}

impl AppState {
    pub fn engine(&self) -> MutexGuard<'_, AudioEngine> {
        self.engine.lock().unwrap_or_else(|e| e.into_inner())
    }
}
