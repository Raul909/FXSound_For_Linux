//! Puts the chosen theme, dark or light, on the window.
//!
//! Two toolkits draw the window, so there are two parts to it. The page has
//! its own colours for each theme (`src/index.css`). GTK draws the title bar
//! (on Wayland) and the lists that the selectors open, and is told here.

use crate::settings::Theme;

/// The script that sets the page's theme. Run it before the page draws: the
/// settings only reach the page a moment later, and until then a light window
/// would flash dark.
pub fn page_script(theme: Theme) -> &'static str {
    match theme {
        Theme::Dark => "document.documentElement.dataset.theme = 'dark'",
        Theme::Light => "document.documentElement.dataset.theme = 'light'",
    }
}

/// Give GTK's parts of the window the same theme. Must run on the main thread.
#[cfg(target_os = "linux")]
pub fn apply_to_gtk(theme: Theme) {
    use gtk::prelude::*;

    let Some(gtk_settings) = gtk::Settings::default() else {
        return;
    };
    gtk_settings.set_gtk_application_prefer_dark_theme(theme == Theme::Dark);
    match theme {
        Theme::Dark => restore_desktop_theme(&gtk_settings),
        Theme::Light => replace_dark_desktop_theme(&gtk_settings),
    }
}

#[cfg(not(target_os = "linux"))]
pub fn apply_to_gtk(_theme: Theme) {}

/// The desktop's own dark GTK theme, while its light sibling stands in for it.
#[cfg(target_os = "linux")]
static REPLACED: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// A dark desktop theme stays dark whatever GTK is asked to prefer, so use its
/// light sibling instead.
#[cfg(target_os = "linux")]
fn replace_dark_desktop_theme(gtk_settings: &gtk::Settings) {
    use gtk::prelude::*;

    let name = gtk_settings.gtk_theme_name().unwrap_or_default();
    if let Some(light) = light_sibling(&name) {
        gtk_settings.set_gtk_theme_name(Some(light));
        *REPLACED.lock().unwrap_or_else(|e| e.into_inner()) = Some(name.to_string());
    }
}

/// Undo [`replace_dark_desktop_theme`]. Preferring dark is not enough: not
/// every light sibling has a dark variant.
#[cfg(target_os = "linux")]
fn restore_desktop_theme(gtk_settings: &gtk::Settings) {
    use gtk::prelude::*;

    let replaced = REPLACED.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(name) = replaced {
        gtk_settings.set_gtk_theme_name(Some(&name));
    }
}

/// The light theme that belongs to a dark one: Yaru for Yaru-dark. `None` if
/// the name doesn't say that the theme is dark.
#[cfg(any(target_os = "linux", test))]
fn light_sibling(name: &str) -> Option<&str> {
    name.strip_suffix("-dark")
        .or_else(|| name.strip_suffix("-Dark"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_desktop_themes_have_a_light_sibling() {
        assert_eq!(light_sibling("Yaru-dark"), Some("Yaru"));
        assert_eq!(light_sibling("Mint-Y-Dark"), Some("Mint-Y"));
        for name in ["Adwaita", "Dracula", "Darkly", ""] {
            assert_eq!(light_sibling(name), None, "{name}");
        }
    }

    #[test]
    fn the_page_gets_the_name_that_the_settings_file_uses() {
        for theme in [Theme::Dark, Theme::Light] {
            let name = serde_json::to_value(theme).unwrap();
            let name = name.as_str().unwrap();
            assert!(page_script(theme).ends_with(&format!("= '{name}'")));
        }
    }
}
