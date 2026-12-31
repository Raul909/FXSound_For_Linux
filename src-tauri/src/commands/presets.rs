//! The user's own presets.
//!
//! Saved and imported presets live in the settings (`custom_presets`). Each
//! command returns the settings, so the window can show the list and the
//! preset in use as the backend now has them.

use tauri::{AppHandle, Manager, State};

use super::file_dialog::{self, Texts};
use super::sound;
use crate::settings::{self, CustomPreset, Settings};
use crate::state::AppState;

/// Save the current EQ and effects under `name`, replacing a preset of the
/// same name, and make it the preset in use.
#[tauri::command]
pub fn save_preset(state: State<AppState>, name: String) -> Result<Settings, String> {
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
pub fn delete_preset(state: State<AppState>, name: String) -> Settings {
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
pub async fn import_preset(
    app: AppHandle,
    title: String,
    filter: String,
) -> Result<Option<Settings>, String> {
    let texts = Texts { title, filter }.or("Import a preset", "Tonelynx preset");
    let Some((path, text)) = file_dialog::open(
        &app,
        texts,
        settings::MAX_PRESET_BYTES,
        settings::ERR_NOT_PRESET,
    )?
    else {
        return Ok(None);
    };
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
    sound::load(&mut state.engine(), &preset.eq, &preset.effects);
    log::info!(
        "Imported the preset \"{}\" from {}",
        preset.name,
        path.display()
    );
    Ok(Some(settings))
}

/// Ask where to save, then write the sound in use as a preset file that
/// another Tonelynx, or the website's EQ Lab, can open. `Ok(false)` means the
/// dialog was cancelled.
#[tauri::command]
pub async fn export_preset(app: AppHandle, title: String, filter: String) -> Result<bool, String> {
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
    let texts = Texts { title, filter }.or("Export this preset", "Tonelynx preset");
    let file_name = settings::preset_file_name(&preset.name);
    let Some(path) = file_dialog::save(&app, texts, &file_name, || settings::preset_json(&preset))?
    else {
        return Ok(false);
    };
    log::info!(
        "Exported the preset \"{}\" to {}",
        preset.name,
        path.display()
    );
    Ok(true)
}
