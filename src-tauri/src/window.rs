//! Tonelynx's window: building it, bringing it back, and whether Tonelynx keeps
//! running without it.
//!
//! The window is only a control panel (#518). Closing it can leave Tonelynx
//! running in the background, and `--background` starts without it. It is then
//! destroyed, not hidden: that ends its WebKit web process, which drew the
//! visualizer and was most of Tonelynx's CPU and power use. Opening Tonelynx
//! again from the tray or the app menu builds a fresh window, which reads its
//! state back from the backend.

#[cfg(target_os = "linux")]
use std::sync::{atomic::Ordering, Arc};
use tauri::{AppHandle, Manager, WebviewWindowBuilder};

use crate::settings::Theme;
use crate::state::AppState;
use crate::{graphics, theme, tray};

/// The window's label in `tauri.conf.json`.
pub const MAIN_WINDOW: &str = "main";

/// A tray icon exists and a panel is there to show it.
pub fn tray_shown(state: &AppState) -> bool {
    state.tray.get().is_some() && tray::host_running()
}

/// Whether closing the window should leave Tonelynx running. Until the user
/// chooses, that is the case wherever the tray icon can bring it back.
pub fn keeps_running_when_closed(state: &AppState) -> bool {
    state
        .settings
        .get()
        .and_then(|s| s.run_in_background)
        .unwrap_or_else(|| tray_shown(state))
}

/// Bring the window forward, building it again if it was closed. Must run on
/// the main thread.
pub fn show(app: &AppHandle) {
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
    // If the GPU cannot draw this window, Tonelynx may not survive to say so:
    // leave a note for the next launch (cleared by `ui_ready`).
    let state = app.state::<AppState>();
    graphics::arm(state.graphics, state.config_dir.as_deref());
    let theme = current_theme(&state);
    theme::apply_to_gtk(theme);
    match WebviewWindowBuilder::from_config(app, config)
        .and_then(|b| b.initialization_script(theme::page_script(theme)).build())
    {
        Ok(window) => {
            #[cfg(target_os = "linux")]
            {
                count_paints(app, &window);
                end_web_process_with(&window);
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
pub fn current_theme(state: &AppState) -> Theme {
    state
        .settings
        .get()
        .and_then(|s| s.theme)
        .unwrap_or_default()
}

/// Count GTK's paints of the window, for `commands::sound::get_visualizer_data`.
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

/// End the window's web process when the window is destroyed.
///
/// Wry before 0.57.3 never lets go of a closed window's web view, and from
/// WebKitGTK 2.54 on its process lives as long as the view does: every closed
/// window left about 135 MB behind. Can go once Tauri uses a newer wry.
#[cfg(target_os = "linux")]
fn end_web_process_with(window: &tauri::WebviewWindow) {
    let connected = window.with_webview(|webview| {
        use gtk::prelude::WidgetExt;
        use webkit2gtk::WebViewExt;
        webview
            .inner()
            .connect_destroy(|view| view.terminate_web_process());
    });
    if let Err(e) = connected {
        log::warn!("Cannot end the web process with its window: {e}");
    }
}

/// Tell the GPU guard if WebKit's web process for the window ends: the window
/// then stays blank, and Tonelynx keeps running.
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
