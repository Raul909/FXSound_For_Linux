//! The tray icon, the way back to a window closed into the background (#518).
//!
//! Linux tray icons are StatusNotifierItems, drawn by libayatana-appindicator
//! (or the older libappindicator) and shown by the panel: KDE, Cinnamon,
//! XFCE, MATE, Budgie, and Ubuntu's GNOME through its AppIndicator
//! extension. Plain GNOME (Fedora, Arch, Debian) shows none.
//!
//! Tauri opens that library on first use and panics if it is missing, which
//! would take the whole app down on a system without it. So the library is
//! probed first, and a missing one only means no tray icon.

use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{TrayIcon, TrayIconBuilder};
use tauri::{AppHandle, Wry};

const SHOW: &str = "show";
const POWER: &str = "power";
const QUIT: &str = "quit";

/// What the tray's menu asks the app to do.
pub enum Action {
    ShowWindow,
    SetPower(bool),
    Quit,
}

pub struct Tray {
    show: MenuItem<Wry>,
    power: CheckMenuItem<Wry>,
    quit: MenuItem<Wry>,
    _icon: TrayIcon<Wry>,
}

/// The menu's labels, [open, audio processing, quit], in the interface
/// languages of `src/i18n.js` (English for anything else).
fn labels(language: &str) -> [&'static str; 3] {
    match language {
        "de" => ["FXSound öffnen", "Audioverarbeitung", "FXSound beenden"],
        "es" => [
            "Abrir FXSound",
            "Procesamiento de audio",
            "Salir de FXSound",
        ],
        "fr" => ["Ouvrir FXSound", "Traitement audio", "Quitter FXSound"],
        "it" => ["Apri FXSound", "Elaborazione audio", "Esci da FXSound"],
        "pl" => ["Otwórz FXSound", "Przetwarzanie dźwięku", "Zakończ FXSound"],
        "pt-BR" => [
            "Abrir o FXSound",
            "Processamento de áudio",
            "Sair do FXSound",
        ],
        "tr" => ["FXSound'u aç", "Ses işleme", "FXSound'dan çık"],
        "ru" => ["Открыть FXSound", "Обработка звука", "Выйти из FXSound"],
        "uk" => ["Відкрити FXSound", "Обробка звуку", "Вийти з FXSound"],
        "ja" => ["FXSound を開く", "音声処理", "FXSound を終了"],
        "zh-CN" => ["打开 FXSound", "音效处理", "退出 FXSound"],
        _ => ["Open FXSound", "Audio processing", "Quit FXSound"],
    }
}

/// Whether `code` is one of the interface languages.
pub fn is_language(code: &str) -> bool {
    code == "en" || labels(code) != labels("en")
}

impl Tray {
    /// Create the tray icon, or `None` where it cannot be shown.
    pub fn create(
        app: &AppHandle,
        powered: bool,
        language: &str,
        on_action: impl Fn(&AppHandle, Action) + Send + Sync + 'static,
    ) -> Option<Self> {
        if !library_available() {
            log::info!("No libayatana-appindicator3 or libappindicator3: no tray icon");
            return None;
        }
        let built = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            build(app, powered, language, on_action)
        }));
        match built {
            Ok(Ok(tray)) => Some(tray),
            Ok(Err(e)) => {
                log::warn!("Could not create the tray icon: {e}");
                None
            }
            Err(_) => {
                log::warn!("Creating the tray icon panicked; continuing without it");
                None
            }
        }
    }

    /// Mirror a power change made elsewhere (the window's power button).
    pub fn set_power(&self, enabled: bool) {
        if self.power.is_checked().ok() != Some(enabled) {
            let _ = self.power.set_checked(enabled);
        }
    }

    /// Relabel the menu after the interface language changed.
    pub fn set_language(&self, language: &str) {
        let [show, power, quit] = labels(language);
        let _ = self.show.set_text(show);
        let _ = self.power.set_text(power);
        let _ = self.quit.set_text(quit);
    }
}

fn build(
    app: &AppHandle,
    powered: bool,
    language: &str,
    on_action: impl Fn(&AppHandle, Action) + Send + Sync + 'static,
) -> tauri::Result<Tray> {
    let [show_label, power_label, quit_label] = labels(language);
    let show = MenuItem::with_id(app, SHOW, show_label, true, None::<&str>)?;
    let power = CheckMenuItem::with_id(app, POWER, power_label, true, powered, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, QUIT, quit_label, true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &power, &separator, &quit])?;

    let power_item = power.clone();
    let mut builder = TrayIconBuilder::with_id("fxsound");
    // The panel reads the icon from a file. In a Flatpak the default place,
    // $XDG_RUNTIME_DIR/tray-icon, is private to the sandbox, and the panel
    // would show an empty icon; the app's shared folder is visible outside.
    if let Some(dir) = crate::flatpak::shared_runtime_dir() {
        builder = builder.temp_dir_path(dir.join("tray-icon"));
    }
    let icon = builder
        .icon(tauri::image::Image::from_bytes(include_bytes!(
            "../icons/64x64.png"
        ))?)
        .tooltip("FXSound")
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(move |app, event| match event.id().as_ref() {
            SHOW => on_action(app, Action::ShowWindow),
            // GTK has already flipped the check mark by the time this runs.
            POWER => on_action(
                app,
                Action::SetPower(power_item.is_checked().unwrap_or(true)),
            ),
            QUIT => on_action(app, Action::Quit),
            _ => {}
        })
        .build(app)?;

    Ok(Tray {
        show,
        power,
        quit,
        _icon: icon,
    })
}

/// Whether the tray library can be loaded, opening it the same way Tauri
/// will. It is left loaded: it registers GObject types, which must never be
/// unloaded again.
#[cfg(target_os = "linux")]
fn library_available() -> bool {
    ["libayatana-appindicator3.so.1", "libappindicator3.so.1"]
        .iter()
        .any(|name| {
            let name = std::ffi::CString::new(*name).expect("library names have no NUL");
            // SAFETY: a valid C string and standard flags; the handle is
            // deliberately never closed.
            let handle = unsafe { libc::dlopen(name.as_ptr(), libc::RTLD_LAZY | libc::RTLD_LOCAL) };
            !handle.is_null()
        })
}

#[cfg(not(target_os = "linux"))]
fn library_available() -> bool {
    true
}

/// Whether a panel that shows tray icons is running right now: something
/// owns the StatusNotifierWatcher name on the session bus. Plain GNOME has a
/// session bus but no watcher, so a tray icon there is never seen.
#[cfg(target_os = "linux")]
pub fn host_running() -> bool {
    use gtk::gio;
    use gtk::glib::{self, ToVariant};

    let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) else {
        return false;
    };
    bus.call_sync(
        Some("org.freedesktop.DBus"),
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "NameHasOwner",
        Some(&("org.kde.StatusNotifierWatcher",).to_variant()),
        glib::VariantTy::new("(b)").ok(),
        gio::DBusCallFlags::NONE,
        500,
        gio::Cancellable::NONE,
    )
    .ok()
    .and_then(|reply| reply.get::<(bool,)>())
    .is_some_and(|(owned,)| owned)
}

#[cfg(not(target_os = "linux"))]
pub fn host_running() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn languages_match_the_interface() {
        // The codes offered in src/i18n.js.
        for code in [
            "en", "de", "es", "fr", "it", "pl", "pt-BR", "tr", "ru", "uk", "ja", "zh-CN",
        ] {
            assert!(is_language(code), "{code}");
        }
        assert!(!is_language("xx"));
        assert!(!is_language(""));
        assert_eq!(
            labels("xx"),
            labels("en"),
            "unknown codes fall back to English"
        );
    }
}
