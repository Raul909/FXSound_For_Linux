//! User settings, remembered between launches.
//!
//! Every launch used to start over on the Music preset with power on and the
//! system's output device, whatever the user had set up before. The backend
//! now keeps the EQ, effects, power state and chosen output device in
//! `settings.json` under the app's config directory and applies them before
//! any audio flows, along with the app's own options (visualizer, running in
//! the background).

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::legacy;

/// Writes are coalesced: a slider drag produces dozens of changes a second,
/// but the file is rewritten at most this often.
const SAVE_DELAY: Duration = Duration::from_millis(400);

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Effects {
    pub fidelity: f32,
    pub ambiance: f32,
    pub dynamic: f32,
    pub surround: f32,
    pub bass: f32,
}

impl Effects {
    pub fn set(&mut self, name: &str, value: f32) {
        match name {
            "fidelity" => self.fidelity = value,
            "ambiance" => self.ambiance = value,
            "dynamic" => self.dynamic = value,
            "surround" => self.surround = value,
            "bass" => self.bass = value,
            _ => {}
        }
    }

    pub fn iter(&self) -> [(&'static str, f32); 5] {
        [
            ("fidelity", self.fidelity),
            ("ambiance", self.ambiance),
            ("dynamic", self.dynamic),
            ("surround", self.surround),
            ("bass", self.bass),
        ]
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub powered: bool,
    /// Preset name shown in the UI, or "Custom".
    pub preset: String,
    pub eq: [f32; 10],
    pub effects: Effects,
    /// Output device chosen by the user; `None` lets Tonelynx decide.
    pub output_device: Option<String>,
    /// Draw the spectrum. Off saves the web view's drawing work (#518).
    pub visualizer: bool,
    /// Keep processing audio after the window is closed. `None` until the
    /// user chooses: then it is on wherever a tray icon can be shown.
    pub run_in_background: Option<bool>,
    /// Interface language code (see `src/i18n.js`); English unless chosen.
    pub language: String,
    /// Presets the user saved or imported, shown under the built-in ones.
    pub custom_presets: Vec<CustomPreset>,
    /// The microphone (mic.rs, voice.rs): off until the user turns it on.
    pub mic: MicSettings,
    /// Draw the window on the GPU instead of in software. Read before Tauri
    /// starts, by `graphics.rs`; takes effect on the next launch.
    pub gpu_rendering: bool,
    /// The window's colours. `None` until the user chooses: then it is dark.
    #[serde(deserialize_with = "known_theme")]
    pub theme: Option<Theme>,
}

/// The colours themselves are in `src/index.css`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Dark,
    Light,
}

/// A theme this version doesn't know counts as not chosen. As an error, it
/// would make the whole settings file unreadable, presets included.
fn known_theme<'de, D: serde::Deserializer<'de>>(value: D) -> Result<Option<Theme>, D::Error> {
    let value = serde_json::Value::deserialize(value)?;
    Ok(serde_json::from_value(value).ok())
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MicSettings {
    pub enabled: bool,
    pub mode: crate::voice::NoiseMode,
    pub auto_gain: bool,
    /// The microphone the user chose; `None` lets Tonelynx decide. Belongs to
    /// this machine, so it is never exported.
    pub input: Option<String>,
}

impl Default for MicSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            mode: crate::voice::NoiseMode::Standard,
            auto_gain: true,
            input: None,
        }
    }
}

/// A preset the user saved or imported: a name, ten EQ gains and the five
/// effect amounts. Names never clash with a built-in preset or "Custom".
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CustomPreset {
    pub name: String,
    pub eq: [f32; 10],
    pub effects: Effects,
}

impl Default for CustomPreset {
    fn default() -> Self {
        Self {
            name: String::new(),
            eq: [0.0; 10],
            effects: Effects::default(),
        }
    }
}

impl CustomPreset {
    /// Clamp the values like the engine does.
    fn sanitized(mut self) -> Self {
        self.eq = clamp_eq(self.eq);
        self.effects = clamp_effects(self.effects);
        self
    }
}

fn clamp_eq(eq: [f32; 10]) -> [f32; 10] {
    eq.map(|g| {
        if g.is_finite() {
            g.clamp(-12.0, 12.0)
        } else {
            0.0
        }
    })
}

fn clamp_effects(mut effects: Effects) -> Effects {
    for (name, value) in effects.iter() {
        let value = if value.is_finite() {
            value.clamp(0.0, 100.0)
        } else {
            0.0
        };
        effects.set(name, value);
    }
    effects
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            powered: true,
            preset: "Custom".into(),
            eq: [0.0; 10],
            effects: Effects::default(),
            output_device: None,
            visualizer: true,
            run_in_background: None,
            language: "en".into(),
            custom_presets: Vec::new(),
            mic: MicSettings::default(),
            gpu_rendering: false,
            theme: None,
        }
    }
}

impl Settings {
    /// Clamp values that may have been edited by hand to what the engine
    /// accepts, and drop anything that is not a number.
    pub(crate) fn sanitized(mut self) -> Self {
        self.eq = clamp_eq(self.eq);
        self.effects = clamp_effects(self.effects);
        self.preset = clean_preset(Some(self.preset));
        // Keep the first of each name, drop invalid ones, and cap the list.
        let mut kept: Vec<CustomPreset> = Vec::new();
        for preset in std::mem::take(&mut self.custom_presets) {
            if preset_name_ok(&preset.name)
                && !kept.iter().any(|p| same_name(&p.name, &preset.name))
                && kept.len() < MAX_CUSTOM_PRESETS
            {
                kept.push(preset.sanitized());
            }
        }
        self.custom_presets = kept;
        self.output_device = self.output_device.filter(|d| !d.is_empty());
        self.mic.input = self.mic.input.take().filter(|d| !d.is_empty());
        if !crate::tray::is_language(&self.language) {
            self.language = "en".into();
        }
        self
    }
}

/// A preset name is display text only: keep it short and printable, or fall
/// back to "Custom".
pub fn clean_preset(preset: Option<String>) -> String {
    preset
        // Characters, not bytes, as preset_name_ok counts them: a 64-character
        // Japanese or emoji name must survive a restart.
        .filter(|p| !p.is_empty() && p.chars().count() <= 64 && !p.chars().any(char::is_control))
        .unwrap_or_else(|| "Custom".into())
}

// ── Your presets ──

/// Presets that ship with Tonelynx (`PRESETS` in `src/constants.js`) and the
/// "Custom" placeholder: a saved or imported preset can't take these names.
pub const BUILT_IN_PRESETS: [&str; 11] = [
    "Flat",
    "Music",
    "Movies",
    "Gaming",
    "Podcast",
    "Bass Boost",
    "Vocal Boost",
    "Deep Bass",
    "Treble Boost",
    "Night Mode",
    "Custom",
];

/// Far more than anyone keeps; bounds the settings file.
pub const MAX_CUSTOM_PRESETS: usize = 100;

/// Errors the window translates (keys in `src/i18n.js`).
pub const ERR_PRESET_NAME: &str = "error.presetName";
pub const ERR_NOT_PRESET: &str = "error.notPreset";
pub const ERR_NEWER_PRESET: &str = "error.newerPreset";
pub const ERR_TOO_MANY_PRESETS: &str = "error.tooManyPresets";

fn same_name(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// 1 to 64 printable characters, not only spaces, and not a built-in name.
pub fn preset_name_ok(name: &str) -> bool {
    !name.trim().is_empty()
        && name.chars().count() <= 64
        && !name.chars().any(char::is_control)
        && !BUILT_IN_PRESETS.iter().any(|b| same_name(b, name))
}

/// Add a preset, or replace the one with the same name (in place, so the
/// menu keeps its order).
pub fn upsert_preset(list: &mut Vec<CustomPreset>, preset: CustomPreset) -> Result<(), String> {
    let preset = CustomPreset {
        name: preset.name.trim().to_string(),
        ..preset.sanitized()
    };
    if !preset_name_ok(&preset.name) {
        return Err(ERR_PRESET_NAME.into());
    }
    if let Some(existing) = list.iter_mut().find(|p| same_name(&p.name, &preset.name)) {
        *existing = preset;
    } else if list.len() >= MAX_CUSTOM_PRESETS {
        return Err(ERR_TOO_MANY_PRESETS.into());
    } else {
        list.push(preset);
    }
    Ok(())
}

/// Where an imported preset goes in the list. A preset of the same name with
/// the same sound is the same preset; one with a different sound is kept,
/// and the import is named "Name (2)", "Name (3)"…, never overwriting yours.
pub fn name_for_import(list: &[CustomPreset], preset: &CustomPreset) -> String {
    let taken = |n: &str| list.iter().find(|p| same_name(&p.name, n));
    match taken(&preset.name) {
        None => return preset.name.clone(),
        Some(p) if p.eq == preset.eq && p.effects == preset.effects => return p.name.clone(),
        Some(_) => {}
    }
    for i in 2.. {
        let suffix = format!(" ({i})");
        let room = 64 - suffix.chars().count();
        let base: String = preset.name.chars().take(room).collect();
        let name = format!("{}{suffix}", base.trim_end());
        match taken(&name) {
            None => return name,
            Some(p) if p.eq == preset.eq && p.effects == preset.effects => return p.name.clone(),
            Some(_) => {}
        }
    }
    unreachable!("the list is finite")
}

/// A name for an imported preset that can't be used as it is: a built-in
/// name gets " (shared)" added, anything unusable becomes "Shared preset".
pub fn importable_name(name: &str) -> String {
    let name = name.trim();
    if preset_name_ok(name) {
        return name.to_string();
    }
    let shared: String = format!("{name} (shared)");
    if !name.is_empty() && preset_name_ok(&shared) {
        shared
    } else {
        "Shared preset".into()
    }
}

// A preset file holds one preset, wrapped like a configuration file. The
// website's EQ Lab (landing/eq/) writes the same format.
const PRESET_FORMAT: &str = "tonelynx-preset";
const PRESET_VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct PresetFile {
    format: String,
    version: u32,
    name: String,
    eq: [f32; 10],
    #[serde(default)]
    effects: Effects,
}

pub fn preset_json(preset: &CustomPreset) -> String {
    let preset = preset.clone().sanitized();
    let file = PresetFile {
        format: PRESET_FORMAT.into(),
        version: PRESET_VERSION,
        name: preset.name,
        eq: preset.eq,
        effects: preset.effects,
    };
    serde_json::to_string_pretty(&file).expect("presets always serialize")
}

/// Read a preset file. Its name is made usable ([`importable_name`]) and its
/// values clamped; anything that isn't a preset file is refused.
pub fn read_preset(text: &str) -> Result<CustomPreset, String> {
    let file: PresetFile = serde_json::from_str(text).map_err(|_| ERR_NOT_PRESET.to_string())?;
    if ![PRESET_FORMAT, legacy::PRESET_FORMAT].contains(&file.format.as_str()) {
        return Err(ERR_NOT_PRESET.into());
    }
    if file.version > PRESET_VERSION {
        return Err(ERR_NEWER_PRESET.into());
    }
    Ok(CustomPreset {
        name: importable_name(&file.name),
        eq: file.eq,
        effects: file.effects,
    }
    .sanitized())
}

/// A file name for an exported preset: the preset's name with anything a
/// file system might object to replaced.
pub fn preset_file_name(name: &str) -> String {
    let base: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || " -_()".contains(c) {
                c
            } else {
                '-'
            }
        })
        .collect();
    let base = base.trim();
    format!(
        "{}.tonelynx-preset.json",
        if base.is_empty() { "preset" } else { base }
    )
}

// ── Export / import ──
//
// A configuration file is the settings wrapped with a format name and a
// version, so that an unrelated JSON file is refused instead of being read as
// all defaults, and an older Tonelynx can tell a file it does not understand.

const EXPORT_FORMAT: &str = "tonelynx-config";
const EXPORT_VERSION: u32 = 1;

/// Errors the window translates (keys in `src/i18n.js`).
pub const ERR_NOT_CONFIG: &str = "error.notConfig";
pub const ERR_NEWER: &str = "error.newerConfig";

/// A configuration with a hundred presets of 64 four-byte characters each
/// stays under 200 KB; anything much bigger is not one of ours.
pub const MAX_CONFIG_BYTES: u64 = 1024 * 1024;

/// A preset file is well under 2 KB.
pub const MAX_PRESET_BYTES: u64 = 64 * 1024;

#[derive(Serialize, Deserialize)]
struct ExportFile {
    format: String,
    version: u32,
    settings: Settings,
}

/// The settings as a file to keep or share. The output device is left out:
/// device names belong to one machine and mean nothing on another.
pub fn export_json(settings: &Settings) -> String {
    let file = ExportFile {
        format: EXPORT_FORMAT.into(),
        version: EXPORT_VERSION,
        settings: {
            let mut s = settings.clone();
            s.output_device = None;
            s.mic.input = None;
            s.gpu_rendering = false;
            s
        },
    };
    serde_json::to_string_pretty(&file).expect("settings always serialize")
}

/// Read a file written by [`export_json`]. Values are clamped like a
/// hand-edited settings file, and the output device is never taken from it.
pub fn import_json(text: &str) -> Result<Settings, String> {
    let file: ExportFile = serde_json::from_str(text).map_err(|_| ERR_NOT_CONFIG.to_string())?;
    if ![EXPORT_FORMAT, legacy::CONFIG_FORMAT].contains(&file.format.as_str()) {
        return Err(ERR_NOT_CONFIG.into());
    }
    if file.version > EXPORT_VERSION {
        return Err(ERR_NEWER.into());
    }
    let mut settings = file.settings.sanitized();
    settings.output_device = None;
    settings.mic.input = None;
    Ok(settings)
}

/// Whether an exported file has microphone settings (1.5.0 and newer).
pub fn has_mic_settings(text: &str) -> bool {
    #[derive(Deserialize)]
    struct File {
        settings: Part,
    }
    #[derive(Deserialize)]
    struct Part {
        mic: Option<serde::de::IgnoredAny>,
    }
    serde_json::from_str::<File>(text).is_ok_and(|f| f.settings.mic.is_some())
}

/// This computer's settings after importing `imported` (from [`import_json`]).
/// A file never changes what belongs to this computer (the devices in use,
/// and whether its graphics card draws the window),
/// and never switches the microphone on or off: that records the user, so
/// only they do it, in the Microphone tab. A file without microphone settings
/// (`has_mic` false: from before 1.5.0) leaves them as they are, and so does
/// one without a theme.
pub fn apply_import(local: &Settings, imported: Settings, has_mic: bool) -> Settings {
    let mut next = imported;
    next.output_device = local.output_device.clone();
    next.gpu_rendering = local.gpu_rendering;
    next.theme = next.theme.or(local.theme);
    if has_mic {
        next.mic.enabled = local.mic.enabled;
        next.mic.input = local.mic.input.clone();
    } else {
        next.mic = local.mic.clone();
    }
    next
}

/// Where an export goes: the chosen file, with `.json` added to a name without
/// an extension so the import dialog's filter finds it again.
pub fn export_path(mut path: PathBuf) -> PathBuf {
    if path.extension().is_none() {
        path.set_extension("json");
    }
    path
}

/// Write an exported file without ever leaving a half-written one: the text
/// goes to a new file next to it first, and replaces the target only once it
/// is completely on disk.
pub fn write_export(path: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    let name = path
        .file_name()
        .ok_or_else(|| std::io::Error::other("no file name"))?
        .to_string_lossy();
    let tmp = path.with_file_name(format!(".{name}.{}.tmp", std::process::id()));
    let result = (|| {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        std::fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

pub struct SettingsStore {
    path: Option<PathBuf>,
    /// `None` until the first launch has saved anything.
    current: Arc<Mutex<Option<Settings>>>,
    save: Mutex<Option<Sender<()>>>,
    /// The background writer, joined by `flush` so it never writes at the
    /// same time as the final save.
    writer: Mutex<Option<std::thread::JoinHandle<()>>>,
}

impl SettingsStore {
    /// Load settings from `path` (if any) and start the background writer.
    pub fn open(path: Option<PathBuf>) -> Self {
        let loaded = path
            .as_deref()
            .and_then(|p| match std::fs::read_to_string(p) {
                Ok(text) => match serde_json::from_str::<Settings>(&text) {
                    Ok(settings) => Some(settings.sanitized()),
                    Err(e) => {
                        log::warn!("Ignoring unreadable settings file {}: {e}", p.display());
                        None
                    }
                },
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                Err(e) => {
                    log::warn!("Could not read settings file {}: {e}", p.display());
                    None
                }
            });

        let current = Arc::new(Mutex::new(loaded));
        let (save, writer) = path
            .clone()
            .map(|path| {
                let (tx, rx) = mpsc::channel::<()>();
                let current = Arc::clone(&current);
                let writer = std::thread::Builder::new()
                    .name("tonelynx-settings".into())
                    .spawn(move || {
                        while rx.recv().is_ok() {
                            // Let a burst of changes settle, then write once.
                            loop {
                                match rx.recv_timeout(SAVE_DELAY) {
                                    Ok(()) => continue,
                                    Err(RecvTimeoutError::Timeout) => break,
                                    Err(RecvTimeoutError::Disconnected) => break,
                                }
                            }
                            write(&path, &current);
                        }
                    })
                    .expect("failed to spawn the settings writer");
                (tx, writer)
            })
            .unzip();

        Self {
            path,
            current,
            save: Mutex::new(save),
            writer: Mutex::new(writer),
        }
    }

    pub fn get(&self) -> Option<Settings> {
        self.current
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Change the settings and schedule a save.
    pub fn update(&self, change: impl FnOnce(&mut Settings)) {
        {
            let mut current = self.current.lock().unwrap_or_else(|e| e.into_inner());
            let mut next = current.clone().unwrap_or_default();
            change(&mut next);
            if current.as_ref() == Some(&next) {
                return;
            }
            *current = Some(next);
        }
        if let Some(save) = self.save.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            let _ = save.send(());
        }
    }

    /// Write immediately and stop the background writer. Call on exit.
    pub fn flush(&self) {
        // Hang up, then wait for the writer to finish: with a save pending it
        // writes once more as it exits. Writing here at the same time used to
        // race it on the same temp file and could leave an unreadable file,
        // losing the settings on the next launch.
        self.save.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(writer) = self.writer.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = writer.join();
        }
        if let Some(path) = &self.path {
            write(path, &self.current);
        }
    }
}

/// Atomically replace the settings file, so a crash mid-write can never
/// leave it truncated.
fn write(path: &PathBuf, current: &Mutex<Option<Settings>>) {
    let Some(settings) = current.lock().unwrap_or_else(|e| e.into_inner()).clone() else {
        return;
    };
    let result = (|| -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text = serde_json::to_string_pretty(&settings).map_err(std::io::Error::other)?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, path)
    })();
    if let Err(e) = result {
        log::warn!("Could not save settings to {}: {e}", path.display());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exports_get_a_json_extension() {
        assert_eq!(
            export_path(PathBuf::from("/home/u/my-eq")),
            PathBuf::from("/home/u/my-eq.json")
        );
        let named = PathBuf::from("/home/u/my-eq.json");
        assert_eq!(export_path(named.clone()), named);
    }

    fn temp_path(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("tonelynx-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir.join("settings.json")
    }

    #[test]
    fn round_trips_through_disk() {
        let path = temp_path("roundtrip");
        let store = SettingsStore::open(Some(path.clone()));
        assert_eq!(store.get(), None, "first launch has no settings");
        store.update(|s| {
            s.preset = "Bass Boost".into();
            s.eq[0] = 8.0;
            s.effects.set("bass", 90.0);
            s.powered = false;
            s.output_device = Some("alsa_output.usb".into());
            s.visualizer = false;
            s.run_in_background = Some(false);
        });
        store.flush();

        let reopened = SettingsStore::open(Some(path.clone())).get().unwrap();
        assert_eq!(reopened.preset, "Bass Boost");
        assert_eq!(reopened.eq[0], 8.0);
        assert_eq!(reopened.effects.bass, 90.0);
        assert!(!reopened.powered);
        assert_eq!(reopened.output_device.as_deref(), Some("alsa_output.usb"));
        assert!(!reopened.visualizer);
        assert_eq!(reopened.run_in_background, Some(false));
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    /// Quitting right after a change: the background writer is still waiting
    /// out its delay when `flush` runs. The two used to write the same temp
    /// file at once, which could leave an unreadable file and lose the
    /// settings on the next launch.
    #[test]
    fn flush_right_after_a_change_always_leaves_a_readable_file() {
        let path = temp_path("flush-race");
        for i in 0..300 {
            let store = SettingsStore::open(Some(path.clone()));
            store.update(|s| s.eq[0] = (i % 24) as f32 - 12.0);
            store.flush();
            let reopened = SettingsStore::open(Some(path.clone())).get();
            assert_eq!(
                reopened.map(|s| s.eq[0]),
                Some((i % 24) as f32 - 12.0),
                "iteration {i}: settings lost"
            );
        }
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn hand_edited_values_are_clamped_and_unknown_keys_ignored() {
        let path = temp_path("sanitize");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            &path,
            r#"{"eq":[99,-99,0,0,0,0,0,0,0,0],"effects":{"bass":250},"output_device":"","future_key":1}"#,
        )
        .unwrap();
        let s = SettingsStore::open(Some(path.clone())).get().unwrap();
        assert_eq!(s.eq[0], 12.0);
        assert_eq!(s.eq[1], -12.0);
        assert_eq!(s.effects.bass, 100.0);
        assert_eq!(s.output_device, None);
        assert!(s.powered, "missing keys take their defaults");
        assert!(
            s.visualizer,
            "settings from before 1.3.0 keep the visualizer"
        );
        assert_eq!(s.run_in_background, None);
        assert_eq!(s.language, "en", "English unless chosen");
        assert!(!s.gpu_rendering, "software unless chosen");
        assert_eq!(s.theme, None, "dark unless chosen");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    fn sample() -> Settings {
        let mut s = Settings {
            preset: "Bass Boost".into(),
            output_device: Some("alsa_output.usb-headset".into()),
            visualizer: false,
            run_in_background: Some(true),
            language: "pt-BR".into(),
            theme: Some(Theme::Light),
            ..Settings::default()
        };
        s.eq[0] = 6.5;
        s.effects.bass = 80.0;
        s
    }

    #[test]
    fn export_then_import_keeps_everything_but_the_device() {
        let back = import_json(&export_json(&sample())).unwrap();
        assert_eq!(
            back,
            Settings {
                output_device: None,
                ..sample()
            }
        );
    }

    #[test]
    fn import_refuses_files_that_are_not_ours() {
        assert_eq!(import_json("not json").unwrap_err(), ERR_NOT_CONFIG);
        // A settings.json, or any JSON object, is not an exported file.
        assert_eq!(
            import_json(r#"{"eq":[1,2,3,4,5,6,7,8,9,10]}"#).unwrap_err(),
            ERR_NOT_CONFIG
        );
        let foreign = export_json(&sample()).replace(EXPORT_FORMAT, "something-else");
        assert_eq!(import_json(&foreign).unwrap_err(), ERR_NOT_CONFIG);
    }

    #[test]
    fn import_refuses_a_newer_format() {
        let newer = export_json(&sample()).replace("\"version\": 1", "\"version\": 2");
        assert_eq!(import_json(&newer).unwrap_err(), ERR_NEWER);
    }

    #[test]
    fn import_clamps_like_a_hand_edited_file() {
        let wild = export_json(&sample())
            .replace("6.5", "400.0")
            .replace("\"pt-BR\"", "\"xx\"");
        let s = import_json(&wild).unwrap();
        assert_eq!(s.eq[0], 12.0);
        assert_eq!(s.language, "en");
    }

    #[test]
    fn import_cleans_the_preset_name() {
        let long = "x".repeat(200);
        let file = export_json(&sample()).replace("Bass Boost", &long);
        assert_eq!(import_json(&file).unwrap().preset, "Custom");
        let file = export_json(&sample()).replace("Bass Boost", "bad\\u0007name");
        assert_eq!(import_json(&file).unwrap().preset, "Custom");
    }

    #[test]
    fn import_never_switches_the_microphone() {
        let mut file = sample();
        file.mic.enabled = true;
        file.mic.mode = crate::voice::NoiseMode::Isolation;
        file.mic.auto_gain = false;
        let text = export_json(&file);
        assert!(has_mic_settings(&text));

        let mut local = sample();
        local.output_device = Some("alsa_output.here".into());
        local.mic.input = Some("alsa_input.here".into());
        let next = apply_import(&local, import_json(&text).unwrap(), true);
        assert!(
            !next.mic.enabled,
            "a file must not switch the microphone on"
        );
        assert_eq!(next.mic.mode, crate::voice::NoiseMode::Isolation);
        assert!(!next.mic.auto_gain);
        assert_eq!(next.mic.input.as_deref(), Some("alsa_input.here"));
        assert_eq!(next.output_device.as_deref(), Some("alsa_output.here"));

        // Nor off.
        local.mic.enabled = true;
        file.mic.enabled = false;
        let next = apply_import(&local, import_json(&export_json(&file)).unwrap(), true);
        assert!(next.mic.enabled);
    }

    #[test]
    fn import_from_before_the_microphone_keeps_it_as_it_is() {
        let mut value: serde_json::Value = serde_json::from_str(&export_json(&sample())).unwrap();
        value["settings"].as_object_mut().unwrap().remove("mic");
        let text = value.to_string();
        assert!(!has_mic_settings(&text));

        let mut local = sample();
        local.mic.enabled = true;
        local.mic.mode = crate::voice::NoiseMode::Light;
        local.mic.input = Some("alsa_input.here".into());
        let next = apply_import(&local, import_json(&text).unwrap(), false);
        assert_eq!(next.mic, local.mic);
    }

    #[test]
    fn gpu_rendering_stays_with_this_computer() {
        let mut file = sample();
        file.gpu_rendering = true;
        let text = export_json(&file);
        assert!(text.contains("\"gpu_rendering\": false"), "not exported");

        // A hand-edited file that says true still doesn't turn it on here.
        let text = text.replace("\"gpu_rendering\": false", "\"gpu_rendering\": true");
        let mut local = sample();
        let next = apply_import(&local, import_json(&text).unwrap(), true);
        assert!(!next.gpu_rendering);

        // Nor off.
        local.gpu_rendering = true;
        let next = apply_import(&local, import_json(&export_json(&sample())).unwrap(), true);
        assert!(next.gpu_rendering);
    }

    #[test]
    fn an_unknown_theme_does_not_lose_the_settings() {
        for theme in [r#""solarized""#, "7", "null"] {
            let s: Settings =
                serde_json::from_str(&format!(r#"{{"preset":"Movies","theme":{theme}}}"#)).unwrap();
            assert_eq!((s.preset.as_str(), s.theme), ("Movies", None), "{theme}");
        }
        let s: Settings = serde_json::from_str(r#"{"theme":"light"}"#).unwrap();
        assert_eq!(s.theme, Some(Theme::Light));
    }

    #[test]
    fn import_changes_the_theme_only_if_the_file_has_one() {
        let mut file = sample();
        let mut local = sample();
        file.theme = Some(Theme::Dark);
        let next = apply_import(&local, import_json(&export_json(&file)).unwrap(), true);
        assert_eq!(next.theme, Some(Theme::Dark));

        // From before there were themes.
        let mut value: serde_json::Value = serde_json::from_str(&export_json(&file)).unwrap();
        value["settings"].as_object_mut().unwrap().remove("theme");
        local.theme = Some(Theme::Light);
        let next = apply_import(&local, import_json(&value.to_string()).unwrap(), true);
        assert_eq!(next.theme, Some(Theme::Light));
    }

    #[test]
    fn import_ignores_a_device_in_the_file() {
        let file = export_json(&sample()).replace(
            "\"output_device\": null",
            "\"output_device\": \"alsa_output.someone-else\"",
        );
        assert_eq!(import_json(&file).unwrap().output_device, None);
    }

    #[test]
    fn export_replaces_the_file_only_once_complete() {
        let path = temp_path("export");
        let dir = path.parent().unwrap();
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(&path, "old").unwrap();
        write_export(&path, "new").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "new");
        assert_eq!(
            std::fs::read_dir(dir).unwrap().count(),
            1,
            "the temporary file is renamed away"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    fn preset(name: &str) -> CustomPreset {
        CustomPreset {
            name: name.into(),
            eq: [3.0, 2.0, 1.0, 0.0, -1.0, 0.0, 2.0, 3.0, 3.0, 2.0],
            effects: Effects {
                fidelity: 65.0,
                ambiance: 40.0,
                dynamic: 50.0,
                surround: 30.0,
                bass: 45.0,
            },
        }
    }

    #[test]
    fn preset_file_round_trips() {
        let p = preset("Warm vinyl");
        assert_eq!(read_preset(&preset_json(&p)).unwrap(), p);
    }

    #[test]
    fn the_website_format_reads() {
        // What landing/eq/ downloads; effects may be missing.
        let text = r#"{"format":"tonelynx-preset","version":1,"name":"Laptop",
            "eq":[-4,-2,0,0,0,1,3,3,2,1]}"#;
        let p = read_preset(text).unwrap();
        assert_eq!(p.name, "Laptop");
        assert_eq!(p.eq[6], 3.0);
        assert_eq!(p.effects, Effects::default());
    }

    #[test]
    fn files_from_the_old_app_still_read() {
        let preset_file = preset_json(&preset("Warm vinyl"));
        let config_file = export_json(&sample());
        let old =
            |file: &str| file.replace("\"format\": \"tonelynx-", "\"format\": \"fxsound-linux-");
        assert_ne!(old(&preset_file), preset_file);
        assert_eq!(read_preset(&old(&preset_file)), read_preset(&preset_file));
        assert_eq!(import_json(&old(&config_file)), import_json(&config_file));
        assert!(import_json(&old(&config_file)).is_ok());
    }

    #[test]
    fn preset_files_are_checked() {
        assert_eq!(read_preset("{}").unwrap_err(), ERR_NOT_PRESET);
        assert_eq!(
            read_preset(&export_json(&sample())).unwrap_err(),
            ERR_NOT_PRESET
        );
        let newer = preset_json(&preset("X")).replace("\"version\": 1", "\"version\": 2");
        assert_eq!(read_preset(&newer).unwrap_err(), ERR_NEWER_PRESET);
        let short = r#"{"format":"tonelynx-preset","version":1,"name":"X","eq":[1,2,3]}"#;
        assert_eq!(read_preset(short).unwrap_err(), ERR_NOT_PRESET);
        let loud = r#"{"format":"tonelynx-preset","version":1,"name":"X",
            "eq":[99,0,0,0,0,0,0,0,0,-99],"effects":{"bass":500}}"#;
        let p = read_preset(loud).unwrap();
        assert_eq!((p.eq[0], p.eq[9], p.effects.bass), (12.0, -12.0, 100.0));
    }

    #[test]
    fn imported_names_never_take_a_built_in_one() {
        assert_eq!(importable_name("  Late night  "), "Late night");
        assert_eq!(importable_name("music"), "music (shared)");
        assert_eq!(importable_name("Custom"), "Custom (shared)");
        assert_eq!(importable_name(""), "Shared preset");
        assert_eq!(importable_name(&"x".repeat(80)), "Shared preset");
        assert_eq!(importable_name("tab\there"), "Shared preset");
    }

    #[test]
    fn saving_adds_or_replaces_by_name() {
        let mut list = Vec::new();
        upsert_preset(&mut list, preset("A")).unwrap();
        upsert_preset(&mut list, preset("B")).unwrap();
        let mut louder = preset("a ");
        louder.eq[0] = 9.0;
        upsert_preset(&mut list, louder).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!((list[0].name.as_str(), list[0].eq[0]), ("a", 9.0));
        assert_eq!(
            upsert_preset(&mut list, preset("Bass Boost")).unwrap_err(),
            ERR_PRESET_NAME
        );
        assert_eq!(
            upsert_preset(&mut list, preset("   ")).unwrap_err(),
            ERR_PRESET_NAME
        );
    }

    #[test]
    fn saving_stops_at_the_limit() {
        let mut list: Vec<CustomPreset> = (0..MAX_CUSTOM_PRESETS)
            .map(|i| preset(&format!("P{i}")))
            .collect();
        assert_eq!(
            upsert_preset(&mut list, preset("One more")).unwrap_err(),
            ERR_TOO_MANY_PRESETS
        );
        // Replacing one still works at the limit.
        upsert_preset(&mut list, preset("P0")).unwrap();
    }

    #[test]
    fn hand_edited_presets_are_cleaned() {
        let mut s = Settings::default();
        let mut wild = preset("Ok");
        wild.eq[0] = f32::NAN;
        s.custom_presets = vec![
            wild,
            preset("ok"),
            preset("Music"),
            preset(""),
            preset("Two"),
        ];
        let s = s.sanitized();
        let names: Vec<&str> = s.custom_presets.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Ok", "Two"]);
        assert_eq!(s.custom_presets[0].eq[0], 0.0);
    }

    #[test]
    fn long_multibyte_names_survive_a_restart() {
        let name = "夜".repeat(64);
        let mut list = Vec::new();
        upsert_preset(&mut list, preset(&name)).unwrap();
        let s = Settings {
            preset: name.clone(),
            custom_presets: list,
            ..Settings::default()
        }
        .sanitized();
        assert_eq!(s.preset, name);
        assert_eq!(s.custom_presets.len(), 1);
        assert_eq!(clean_preset(Some("夜".repeat(65))), "Custom");
    }

    #[test]
    fn importing_never_overwrites_one_of_yours() {
        let mine = vec![preset("Night"), preset("Night (2)")];
        let mut theirs = preset("night");
        // Same sound: it's the same preset, nothing new.
        assert_eq!(name_for_import(&mine, &theirs), "Night");
        // A different sound under a taken name gets the next free one.
        theirs.eq[0] = -6.0;
        assert_eq!(name_for_import(&mine, &theirs), "night (3)");
        assert_eq!(name_for_import(&mine, &preset("Day")), "Day");
        // Long names are shortened to fit the suffix.
        let long = preset(&"x".repeat(64));
        let mut other = long.clone();
        other.eq[0] = 1.0;
        let name = name_for_import(&[long], &other);
        assert_eq!(name.chars().count(), 64);
        assert!(name.ends_with(" (2)") && preset_name_ok(&name));
    }

    #[test]
    fn the_largest_configuration_imports() {
        let name: String = "♪".repeat(63);
        let mut s = sample();
        s.custom_presets = (0..MAX_CUSTOM_PRESETS)
            .map(|i| CustomPreset {
                name: format!("{name}{}", char::from_u32(0x4E00 + i as u32).unwrap()),
                eq: [-12.0; 10],
                effects: Effects {
                    fidelity: 100.0,
                    ambiance: 100.0,
                    dynamic: 100.0,
                    surround: 100.0,
                    bass: 100.0,
                },
            })
            .collect();
        let text = export_json(&s);
        assert!(
            (text.len() as u64) < MAX_CONFIG_BYTES,
            "{} bytes",
            text.len()
        );
        assert_eq!(
            import_json(&text).unwrap().custom_presets.len(),
            MAX_CUSTOM_PRESETS
        );
    }

    #[test]
    fn microphone_settings_default_off_and_never_export_the_device() {
        let s = Settings::default();
        assert!(!s.mic.enabled);
        assert_eq!(s.mic.mode, crate::voice::NoiseMode::Standard);
        let mut s = sample();
        s.mic = MicSettings {
            enabled: true,
            mode: crate::voice::NoiseMode::Isolation,
            auto_gain: false,
            input: Some("alsa_input.usb-headset".into()),
        };
        let back = import_json(&export_json(&s)).unwrap();
        assert!(back.mic.enabled && !back.mic.auto_gain);
        assert_eq!(back.mic.mode, crate::voice::NoiseMode::Isolation);
        assert_eq!(back.mic.input, None);
        // An older settings file without "mic" reads as off.
        let old: Settings = serde_json::from_str(r#"{"preset":"Music"}"#).unwrap();
        assert!(!old.mic.enabled);
    }

    #[test]
    fn exported_configuration_keeps_your_presets() {
        let mut s = sample();
        s.custom_presets = vec![preset("Mine")];
        assert_eq!(
            import_json(&export_json(&s)).unwrap().custom_presets,
            s.custom_presets
        );
    }

    #[test]
    fn preset_file_names_are_safe() {
        assert_eq!(
            preset_file_name("Warm vinyl"),
            "Warm vinyl.tonelynx-preset.json"
        );
        assert_eq!(preset_file_name("a/b:c"), "a-b-c.tonelynx-preset.json");
        assert_eq!(preset_file_name("  "), "preset.tonelynx-preset.json");
    }

    #[test]
    fn corrupt_file_is_ignored() {
        let path = temp_path("corrupt");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "{not json").unwrap();
        assert_eq!(SettingsStore::open(Some(path.clone())).get(), None);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }
}
