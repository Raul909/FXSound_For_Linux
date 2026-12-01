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

use std::path::{Path, PathBuf};

/// Must match `autostart:` in `snap/snapcraft.yaml`.
pub const FILE_NAME: &str = "fxsound-linux.desktop";

/// Command-line flag: start without opening the window.
pub const BACKGROUND_FLAG: &str = "--background";

/// Where FXSound's autostart entry lives for this install, if anywhere.
pub fn entry_path() -> Option<PathBuf> {
    let env = |key: &str| std::env::var_os(key).map(PathBuf::from);
    autostart_dir(env("SNAP_USER_DATA"), env("XDG_CONFIG_HOME"), env("HOME"))
        .map(|dir| dir.join(FILE_NAME))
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
/// .deb or .rpm, and just the app's name for the snap, where snapd supplies
/// the command and uses only the arguments.
fn launch_command() -> Option<String> {
    if std::env::var_os("SNAP").is_some() {
        return Some("fxsound-linux".into());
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
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=FXSound\n\
         Comment=Process system audio with FXSound from login\n\
         Exec={command} {BACKGROUND_FLAG}\n\
         Icon=fxsound-linux\n\
         Terminal=false\n\
         NoDisplay=false\n\
         X-GNOME-Autostart-enabled=true\n"
    )
}

/// Whether an entry file asks to be started: present and not switched off.
fn entry_enabled(text: &str) -> bool {
    !text.lines().map(str::trim).any(|line| {
        line.eq_ignore_ascii_case("Hidden=true")
            || line.eq_ignore_ascii_case("X-GNOME-Autostart-enabled=false")
    })
}

pub fn is_enabled() -> bool {
    entry_path()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .is_some_and(|text| entry_enabled(&text))
}

/// Add or remove the autostart entry.
pub fn set_enabled(enabled: bool) -> Result<(), String> {
    let path = entry_path().ok_or("No autostart folder (HOME is not set)")?;
    if enabled {
        let command = launch_command().ok_or("Could not find FXSound's own program path")?;
        write_entry(&path, &desktop_entry(&command)).map_err(|e| e.to_string())
    } else {
        match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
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
    let wanted = desktop_entry(&command);
    if current != wanted {
        match write_entry(&path, &wanted) {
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
        assert!(!entry_enabled(&entry.replace(
            "X-GNOME-Autostart-enabled=true",
            "X-GNOME-Autostart-enabled=false"
        )));
    }
}
