//! Saving the whole configuration to a file, and loading one back.

use std::time::Duration;
use tauri::{AppHandle, Manager};

use super::file_dialog::{self, Texts};
use super::{microphone, sound};
use crate::settings::{self, Settings};
use crate::state::AppState;
use crate::{theme, window};

/// Ask where to save, then write the configuration there. `Ok(false)` means
/// the dialog was cancelled.
#[tauri::command]
pub async fn export_settings(
    app: AppHandle,
    title: String,
    filter: String,
) -> Result<bool, String> {
    let texts = Texts { title, filter }.or("Export configuration", "Tonelynx configuration");
    let current = || {
        let state = app.state::<AppState>();
        settings::export_json(&state.settings.get().unwrap_or_default())
    };
    let Some(path) = file_dialog::save(&app, texts, "tonelynx-config.json", current)? else {
        return Ok(false);
    };
    log::info!("Exported the configuration to {}", path.display());
    Ok(true)
}

/// Ask for a configuration file and make it the current one. Returns the new
/// settings, or `None` if the dialog was cancelled. The output device in use
/// is kept: it belongs to this machine, not to the file.
#[tauri::command]
pub async fn import_settings(
    app: AppHandle,
    title: String,
    filter: String,
) -> Result<Option<Settings>, String> {
    let texts = Texts { title, filter }.or("Import configuration", "Tonelynx configuration");
    let Some((path, text)) = file_dialog::open(
        &app,
        texts,
        settings::MAX_CONFIG_BYTES,
        settings::ERR_NOT_CONFIG,
    )?
    else {
        return Ok(None);
    };
    let imported = settings::import_json(&text)?;
    let has_mic = settings::has_mic_settings(&text);

    let state = app.state::<AppState>();
    sound::load(&mut state.engine(), &imported.eq, &imported.effects);
    // Applied over the current settings inside one update, so a device
    // change reported meanwhile can't be overwritten by an older one.
    let mut imported = imported;
    state.settings.update(|s| {
        *s = settings::apply_import(s, imported.clone(), has_mic);
        imported = s.clone();
    });
    microphone::sync(&app, Duration::ZERO);
    // The theme is read when this runs: the switch may have been used since.
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        theme::apply_to_gtk(window::current_theme(&handle.state::<AppState>()));
    });
    // Power and language also show in the tray menu.
    sound::apply_power(&app, imported.powered);
    if let Some(tray) = state.tray.get() {
        tray.set_language(&imported.language);
    }
    log::info!("Imported the configuration from {}", path.display());
    Ok(Some(imported))
}
