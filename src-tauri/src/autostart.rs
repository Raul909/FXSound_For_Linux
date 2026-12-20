//! Start FXSound when the user logs in, in the background (#518).
//!
//! This is the freedesktop autostart mechanism: a `.desktop` file in
//! `~/.config/autostart` that the session starts at login. FXSound starts
//! with `--background`, so it routes and processes audio without opening a
//! window. The file's existence is the setting, so removing the entry in the
//! desktop's own startup-apps tool turns the option off here as well.
//!
//! Under snap confinement the app cannot write the real `~/.config`. snapd
//! instead starts the snap's app from `$SNAP_USER_DATA/.config/autostart`,
//! with the arguments from the file's `Exec=` line. `snap/snapcraft.yaml`
//! names this file in the app's `autostart:` key, and the names must match.
//!
//! A Flatpak asks the desktop's Background portal (portal.rs), which writes
//! `<app ID>.desktop` in the real autostart folder for it. That needs no
//! access to the folder, which is what Flathub wants. Desktops without the
//! portal (sway, Hyprland, Xfce and others) get FXSound's own entry instead,
//! if the sandbox can reach the folder: the manifest in flatpak/ grants it
//! (`--filesystem=xdg-config/autostart:create`), Flatpak says where it is in
//! `HOST_XDG_CONFIG_HOME` when it isn't `~/.config`, and the entry starts the
//! app with `flatpak run`, since the binary's path only exists in the sandbox.
//! Where the sandbox can't see the folder, a marker in its own config folder
//! remembers what the portal was last asked for.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Serialises changes, so a quick on-off-on in Settings cannot interleave
/// one request's write with another's removal.
static CHANGING: Mutex<()> = Mutex::new(());

/// Must match `autostart:` in `snap/snapcraft.yaml`.
pub const FILE_NAME: &str = "fxsound-linux.desktop";

/// Command-line flag: start without opening the window.
pub const BACKGROUND_FLAG: &str = "--background";

/// Where FXSound's autostart entry lives for this install, if anywhere.
pub fn entry_path() -> Option<PathBuf> {
    let env = |key: &str| std::env::var_os(key).map(PathBuf::from);
    let config_home = if crate::flatpak::app_id().is_some() {
        env("HOST_XDG_CONFIG_HOME")
    } else {
        env("XDG_CONFIG_HOME")
    };
    autostart_dir(env("SNAP_USER_DATA"), config_home, env("HOME")).map(|dir| dir.join(FILE_NAME))
}

fn autostart_dir(
    snap_user_data: Option<PathBuf>,
    xdg_config_home: Option<PathBuf>,
    home: Option<PathBuf>,
) -> Option<PathBuf> {
    if let Some(data) = snap_user_data.filter(|p| p.is_absolute()) {
        return Some(data.join(".config").join("autostart"));
    }
    // The spec says to ignore a relative XDG_CONFIG_HOME.
    xdg_config_home
        .filter(|p| p.is_absolute())
        .or_else(|| home.filter(|p| p.is_absolute()).map(|h| h.join(".config")))
        .map(|config| config.join("autostart"))
}

/// The program the session should start: the AppImage file itself rather
/// than the binary inside its temporary mount, the installed binary for a
/// .deb or .rpm, just the app's name for the snap, where snapd supplies
/// the command and uses only the arguments, and `flatpak run` for a Flatpak.
fn launch_command() -> Option<String> {
    if std::env::var_os("SNAP").is_some() {
        return Some("fxsound-linux".into());
    }
    if let Some(id) = crate::flatpak::app_id() {
        return Some(crate::flatpak::launch_command(&id));
    }
    let program = std::env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::current_exe().ok())?;
    quote_exec_arg(program.to_str()?)
}

/// Quote one argument for a desktop entry's `Exec=` key. The spec allows
/// unquoted arguments only without reserved characters. Inside double quotes,
/// `"`, `` ` ``, `$` and `\` take a backslash. That backslash is then escaped
/// again, because `Exec` is a string value. `%` starts a field code and is
/// doubled. A path with a control character cannot be written at all.
fn quote_exec_arg(arg: &str) -> Option<String> {
    if arg.is_empty() || arg.chars().any(char::is_control) {
        return None;
    }
    let plain = arg
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "/._+-,:@".contains(c));
    if plain {
        return Some(arg.to_string());
    }
    let mut quoted = String::from("\"");
    for c in arg.chars() {
        match c {
            '"' | '`' | '$' => {
                quoted.push_str("\\\\");
                quoted.push(c);
            }
            '\\' => quoted.push_str("\\\\\\\\"),
            '%' => quoted.push_str("%%"),
            _ => quoted.push(c),
        }
    }
    quoted.push('"');
    Some(quoted)
}

fn desktop_entry(command: &str) -> String {
    let icon = crate::flatpak::icon_name();
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=FXSound\n\
         Comment=Process system audio with FXSound from login\n\
         Exec={command} {BACKGROUND_FLAG}\n\
         Icon={icon}\n\
         Terminal=false\n\
         NoDisplay=false\n\
         X-GNOME-Autostart-enabled=true\n"
    )
}

/// The `[Desktop Entry]` group's keys and values, with the whitespace around
/// `=` that the spec allows removed.
fn entry_keys(text: &str) -> impl Iterator<Item = (&str, &str)> {
    let mut in_entry = false;
    text.lines().filter_map(move |line| {
        let line = line.trim();
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            return None;
        }
        if !in_entry || line.starts_with('#') {
            return None;
        }
        let (key, value) = line.split_once('=')?;
        Some((key.trim(), value.trim()))
    })
}

/// Whether an entry file asks to be started: present and not switched off.
fn entry_enabled(text: &str) -> bool {
    !entry_keys(text).any(|(key, value)| {
        (key == "Hidden" && value.eq_ignore_ascii_case("true"))
            || (key == "X-GNOME-Autostart-enabled" && value.eq_ignore_ascii_case("false"))
    })
}

/// `text` with its `[Desktop Entry]` `Exec` line set to `exec`, or `None` if
/// it already is (or has none). Every other line, such as an `OnlyShowIn`
/// the user added, stays as it was.
fn with_exec(text: &str, exec: &str) -> Option<String> {
    let mut in_entry = false;
    let mut found = false;
    let mut changed = false;
    let mut out = String::with_capacity(text.len() + 64);
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_entry = trimmed == "[Desktop Entry]";
        } else if in_entry && !found {
            if let Some((key, value)) = trimmed.split_once('=') {
                if key.trim() == "Exec" {
                    found = true;
                    if value.trim() != exec {
                        out.push_str("Exec=");
                        out.push_str(exec);
                        out.push('\n');
                        changed = true;
                        continue;
                    }
                }
            }
        }
        out.push_str(line);
        out.push('\n');
    }
    changed.then_some(out)
}

/// The error the window shows when the desktop says no.
pub const DENIED: &str = "error.autostartDenied";
/// The error the window shows when a Flatpak has no way to start at login.
pub const UNAVAILABLE: &str = "error.autostartUnavailable";

/// Shown by the desktop when it asks the user.
const PORTAL_REASON: &str = "FXSound starts at login to process your audio, without its window.";

fn file_enabled(path: Option<PathBuf>) -> bool {
    path.and_then(|path| std::fs::read_to_string(path).ok())
        .is_some_and(|text| entry_enabled(&text))
}

pub fn is_enabled() -> bool {
    let Some(id) = crate::flatpak::app_id() else {
        return file_enabled(entry_path());
    };
    if folder_visible() {
        file_enabled(entry_path()) || file_enabled(portal_entry_path(&id))
    } else {
        portal_marker().is_some_and(|marker| marker.exists())
    }
}

/// Whether the sandbox can see the real autostart folder (outside a Flatpak
/// it always can).
fn folder_visible() -> bool {
    entry_path()
        .and_then(|path| path.parent().map(Path::is_dir))
        .unwrap_or(false)
}

/// The entry the Background portal writes for the app.
fn portal_entry_path(app_id: &str) -> Option<PathBuf> {
    Some(entry_path()?.parent()?.join(format!("{app_id}.desktop")))
}

/// Present while FXSound has asked the portal to start it at login. It lives
/// in the sandbox's own config folder (`~/.var/app/<ID>/config`).
fn portal_marker() -> Option<PathBuf> {
    let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from)?;
    config
        .is_absolute()
        .then(|| config.join("fxsound-autostart-portal"))
}

fn set_portal_marker(enabled: bool) {
    let Some(marker) = portal_marker() else {
        return;
    };
    let result = if enabled {
        std::fs::write(&marker, "")
    } else {
        std::fs::remove_file(&marker)
    };
    if let Err(e) = result.or_else(ignore_missing) {
        log::warn!("Could not update {}: {e}", marker.display());
    }
}

fn ignore_missing(e: std::io::Error) -> std::io::Result<()> {
    if e.kind() == std::io::ErrorKind::NotFound {
        Ok(())
    } else {
        Err(e)
    }
}

/// Add or remove the autostart entry. In a Flatpak an error may be
/// [`DENIED`] or [`UNAVAILABLE`], which the window translates.
pub fn set_enabled(enabled: bool) -> Result<(), String> {
    let _changing = CHANGING.lock().unwrap_or_else(|e| e.into_inner());
    if crate::flatpak::app_id().is_some() {
        return set_enabled_in_flatpak(enabled);
    }
    set_own_entry(enabled)
}

/// Write or remove FXSound's own entry.
fn set_own_entry(enabled: bool) -> Result<(), String> {
    let path = entry_path().ok_or("No autostart folder (HOME is not set)")?;
    if enabled {
        let command = launch_command().ok_or("Could not find FXSound's own program path")?;
        write_entry(&path, &desktop_entry(&command)).map_err(|e| e.to_string())
    } else {
        std::fs::remove_file(&path)
            .or_else(ignore_missing)
            .map_err(|e| e.to_string())
    }
}

fn set_enabled_in_flatpak(enabled: bool) -> Result<(), String> {
    use crate::portal::{self, Error};
    let answer =
        portal::request_background(enabled, &["fxsound-linux", BACKGROUND_FLAG], PORTAL_REASON);
    match answer {
        Ok(granted) if granted.autostart == enabled => {
            log::info!(
                "The desktop {} FXSound at login",
                if enabled {
                    "will start"
                } else {
                    "no longer starts"
                }
            );
            remove_own_entry_quietly();
            set_portal_marker(enabled);
            Ok(())
        }
        Ok(_) => Err("The desktop did not change its startup apps".into()),
        // Turning it off always removes the portal's entry, even when the
        // desktop doesn't let FXSound run in the background.
        Err(Error::Denied) if !enabled => {
            remove_own_entry_quietly();
            set_portal_marker(false);
            Ok(())
        }
        Err(Error::Denied) => Err(DENIED.into()),
        Err(Error::Unavailable(why)) => {
            log::info!("No Background portal ({why}); using an autostart entry");
            set_portal_marker(false);
            if folder_visible() {
                // An entry a portal wrote before (on another desktop, say)
                // would otherwise start FXSound twice, or after "off".
                remove_portal_entry_quietly();
                set_own_entry(enabled)
            } else if enabled {
                Err(UNAVAILABLE.into())
            } else {
                Ok(())
            }
        }
        Err(Error::Failed(why)) => Err(why),
    }
}

fn remove_portal_entry_quietly() {
    let Some(path) = crate::flatpak::app_id().and_then(|id| portal_entry_path(&id)) else {
        return;
    };
    if let Err(e) = std::fs::remove_file(&path).or_else(ignore_missing) {
        log::warn!("Could not remove {}: {e}", path.display());
    }
}

/// The portal's entry replaces one FXSound wrote itself (1.6.0, or before the
/// desktop had the portal), so the app doesn't start twice. Without access to
/// the folder there is nothing to remove.
fn remove_own_entry_quietly() {
    if !folder_visible() {
        return;
    }
    if let Some(path) = entry_path() {
        if let Err(e) = std::fs::remove_file(&path).or_else(ignore_missing) {
            log::warn!("Could not remove {}: {e}", path.display());
        }
    }
}

/// Keep an enabled entry pointing at the program running now. AppImage file
/// names carry the version, so after an update the entry would otherwise
/// keep starting the old download, or nothing once that file is deleted.
pub fn refresh() {
    let Some(path) = entry_path() else { return };
    let Ok(current) = std::fs::read_to_string(&path) else {
        return;
    };
    if !entry_enabled(&current) {
        return;
    }
    let Some(command) = launch_command() else {
        return;
    };
    if let Some(updated) = with_exec(&current, &format!("{command} {BACKGROUND_FLAG}")) {
        match write_entry(&path, &updated) {
            Ok(()) => log::info!("Updated the autostart entry to start {command}"),
            Err(e) => log::warn!("Could not update {}: {e}", path.display()),
        }
    }
}

fn write_entry(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("desktop.tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snap_entries_go_where_snapd_looks() {
        assert_eq!(
            autostart_dir(
                Some("/home/u/snap/fxsound-linux/7".into()),
                Some("/home/u/.config".into()),
                Some("/home/u".into()),
            ),
            Some("/home/u/snap/fxsound-linux/7/.config/autostart".into())
        );
    }

    #[test]
    fn follows_xdg_config_home_then_home() {
        assert_eq!(
            autostart_dir(None, Some("/cfg".into()), Some("/home/u".into())),
            Some("/cfg/autostart".into())
        );
        // A relative XDG_CONFIG_HOME is invalid and ignored.
        assert_eq!(
            autostart_dir(None, Some("cfg".into()), Some("/home/u".into())),
            Some("/home/u/.config/autostart".into())
        );
        assert_eq!(autostart_dir(None, None, None), None);
    }

    #[test]
    fn exec_arguments_are_quoted_per_the_desktop_entry_spec() {
        assert_eq!(
            quote_exec_arg("/usr/bin/fxsound-linux").as_deref(),
            Some("/usr/bin/fxsound-linux")
        );
        assert_eq!(
            quote_exec_arg("/home/u/My Apps/fxsound.AppImage").as_deref(),
            Some("\"/home/u/My Apps/fxsound.AppImage\"")
        );
        assert_eq!(
            quote_exec_arg("/a/$b\"c`d").as_deref(),
            Some(r#""/a/\\$b\\"c\\`d""#)
        );
        assert_eq!(quote_exec_arg("/a/b\\c").as_deref(), Some(r#""/a/b\\\\c""#));
        assert_eq!(quote_exec_arg("/a/100%").as_deref(), Some("\"/a/100%%\""));
        assert_eq!(quote_exec_arg("/a/b\nc"), None);
        assert_eq!(quote_exec_arg(""), None);
    }

    #[test]
    fn entry_starts_in_the_background() {
        let entry = desktop_entry("/usr/bin/fxsound-linux");
        assert!(entry.starts_with("[Desktop Entry]\n"));
        assert!(entry.contains("\nExec=/usr/bin/fxsound-linux --background\n"));
        assert!(entry_enabled(&entry));
    }

    #[test]
    fn entries_switched_off_by_the_desktop_count_as_off() {
        let entry = desktop_entry("fxsound-linux");
        assert!(!entry_enabled(&format!("{entry}Hidden=true\n")));
        assert!(
            !entry_enabled(&format!("{entry}Hidden = true\n")),
            "spaces around ="
        );
        assert!(
            entry_enabled(&format!("{entry}[Desktop Action x]\nHidden=true\n")),
            "only the [Desktop Entry] group counts"
        );
        assert!(!entry_enabled(&entry.replace(
            "X-GNOME-Autostart-enabled=true",
            "X-GNOME-Autostart-enabled=false"
        )));
    }

    #[test]
    fn refreshing_changes_only_the_exec_line() {
        let entry = format!(
            "{}OnlyShowIn=KDE;\n",
            desktop_entry("/home/u/fxsound-linux_1.2.1_amd64.AppImage")
        );
        let updated = with_exec(
            &entry,
            "/home/u/fxsound-linux_1.3.0_amd64.AppImage --background",
        )
        .expect("a new path is written");
        assert!(
            updated.contains("\nExec=/home/u/fxsound-linux_1.3.0_amd64.AppImage --background\n")
        );
        assert!(
            updated.contains("\nOnlyShowIn=KDE;\n"),
            "the user's keys stay"
        );
        assert_eq!(updated.lines().count(), entry.lines().count());
        assert_eq!(
            with_exec(
                &updated,
                "/home/u/fxsound-linux_1.3.0_amd64.AppImage --background"
            ),
            None,
            "nothing to do when it already matches"
        );
    }
}
