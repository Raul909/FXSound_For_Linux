//! App options, mostly for the Settings tab: the window's look and language,
//! running in the background, starting at login and quitting.

use tauri::{AppHandle, Manager, State};

use crate::settings::Theme;
use crate::state::AppState;
use crate::{autostart, graphics, theme, tray, window};

/// Options shown in the window's Settings tab.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppOptions {
    visualizer: bool,
    /// Whether closing the window leaves Tonelynx running.
    run_in_background: bool,
    /// Whether a tray icon is shown, i.e. a way back to a closed window
    /// other than opening Tonelynx from the app menu.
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
pub async fn get_app_options(app: AppHandle) -> AppOptions {
    let state = app.state::<AppState>();
    let settings = state.settings.get().unwrap_or_default();
    let tray = window::tray_shown(&state);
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
pub fn set_gpu_rendering(state: State<AppState>, enabled: bool) {
    state.settings.update(|s| s.gpu_rendering = enabled);
}

/// The page is up and drawing: a window on the GPU works here.
#[tauri::command]
pub fn ui_ready(state: State<AppState>) {
    graphics::ready(state.config_dir.as_deref());
}

#[tauri::command]
pub fn set_visualizer(state: State<AppState>, enabled: bool) {
    state.settings.update(|s| s.visualizer = enabled);
}

#[tauri::command]
pub fn set_run_in_background(state: State<AppState>, enabled: bool) {
    state
        .settings
        .update(|s| s.run_in_background = Some(enabled));
}

/// Switch between the dark and the light theme. The page changes its own
/// colours; this remembers the choice and brings GTK's parts in line.
#[tauri::command]
pub fn set_theme(state: State<AppState>, theme: Theme) {
    state.settings.update(|s| s.theme = Some(theme));
    theme::apply_to_gtk(theme);
}

/// Switch the interface language; the tray menu follows at once.
#[tauri::command]
pub fn set_language(state: State<AppState>, language: String) -> Result<(), String> {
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
pub async fn set_autostart(enabled: bool) -> Result<bool, String> {
    autostart::set_enabled(enabled)?;
    Ok(autostart::is_enabled())
}

/// Stop processing, restore the system's output and exit.
#[tauri::command]
pub fn quit(app: AppHandle) {
    app.exit(0);
}
