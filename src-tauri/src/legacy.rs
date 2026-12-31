//! The hand-over from FXSound for Linux, this app's name up to 1.7.1.
//!
//! The first start under the new name takes over the old app's settings,
//! presets and "Start at login", and asks a copy that is still running to
//! quit: two of them would both process the sound. The old settings stay where
//! they are. A snap can reach none of this; there, a configuration file
//! (Settings → Export…, Import…) carries the setup over.

use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::autostart;

const IDENTIFIER: &str = "com.fxsound.linux";
const PROGRAM: &str = "fxsound-linux";

/// How its preset and configuration files name their format. They are still
/// read; new files carry the new name.
pub const PRESET_FORMAT: &str = "fxsound-linux-preset";
pub const CONFIG_FORMAT: &str = "fxsound-linux-config";

/// How long a running copy gets to restore the system's sound and exit. Its
/// own shutdown takes at most 5 s.
const QUIT_TIMEOUT: Duration = Duration::from_secs(6);

/// Whether an audio device belongs to the old app: its output, its microphone
/// or the microphone's internal sink.
pub fn is_device(name: &str) -> bool {
    name.starts_with("fxsound_")
}

/// On the first start under the new name, take over from the old app. Returns
/// whether there was anything to take over. Must run before the settings are
/// first read.
pub fn take_over(config_dir: Option<&Path>) -> bool {
    let Some(new) = config_dir else { return false };
    let Some(old) = new.parent().map(|configs| configs.join(IDENTIFIER)) else {
        return false;
    };
    if !settings_to_copy(&old, new) {
        return false;
    }
    // First, because it saves its settings on the way out.
    stop_running_copies();
    if let Err(e) = copy_settings(&old, new) {
        eprintln!("Could not take over the settings in {}: {e}", old.display());
        return false;
    }
    move_autostart();
    true
}

fn settings_file(config_dir: &Path) -> PathBuf {
    config_dir.join("settings.json")
}

fn settings_to_copy(old: &Path, new: &Path) -> bool {
    settings_file(old).exists() && !settings_file(new).exists()
}

/// Written beside the final file and renamed, so an interrupted copy is never
/// mistaken for the settings.
fn copy_settings(old: &Path, new: &Path) -> io::Result<()> {
    std::fs::create_dir_all(new)?;
    let unfinished = new.join("settings.json.old-app");
    std::fs::copy(settings_file(old), &unfinished)?;
    std::fs::rename(unfinished, settings_file(new))
}

/// If the old app started at login, start this one instead.
fn move_autostart() {
    let Some(new) = autostart::entry_path() else {
        return;
    };
    let old = new.with_file_name(format!("{PROGRAM}.desktop"));
    let Ok(entry) = std::fs::read_to_string(&old) else {
        return;
    };
    if autostart::entry_enabled(&entry) {
        if let Err(e) = autostart::set_enabled(true) {
            eprintln!("Could not take over Start at login: {e}");
            return;
        }
    }
    let _ = std::fs::remove_file(old);
}

/// Ask running copies to quit (they then give the system its own output and
/// microphone back), and wait until they have.
fn stop_running_copies() {
    for pid in running_copies() {
        // SAFETY: kill() has no memory-safety preconditions.
        unsafe { libc::kill(pid, libc::SIGTERM) };
    }
    let start = Instant::now();
    while !running_copies().is_empty() && start.elapsed() < QUIT_TIMEOUT {
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// The old app's processes. Only the user's own: the program behind another
/// user's process cannot be read.
fn running_copies() -> Vec<i32> {
    let Ok(processes) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    processes
        .flatten()
        .filter_map(|process| {
            let pid = process.file_name().to_str()?.parse().ok()?;
            let program = std::fs::read_link(process.path().join("exe")).ok()?;
            is_old_program(&program).then_some(pid)
        })
        .collect()
}

/// Linux adds " (deleted)" once the file is gone, as it is after an upgrade.
fn is_old_program(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.trim_end_matches(" (deleted)") == PROGRAM)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An empty stand-in for `~/.config`.
    fn configs(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("tonelynx-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn settings_are_copied_once_and_never_over_newer_ones() {
        let configs = configs("take-over");
        let (old, new) = (configs.join(IDENTIFIER), configs.join("new"));
        assert!(!settings_to_copy(&old, &new), "nothing to take over");

        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(settings_file(&old), "old").unwrap();
        assert!(settings_to_copy(&old, &new));
        copy_settings(&old, &new).unwrap();
        assert_eq!(std::fs::read_to_string(settings_file(&new)).unwrap(), "old");
        assert!(settings_file(&old).exists(), "the old settings stay");

        assert!(!settings_to_copy(&old, &new), "only the first start");
        std::fs::remove_dir_all(configs).unwrap();
    }

    #[test]
    fn only_the_old_app_is_asked_to_quit() {
        assert!(is_old_program(Path::new("/usr/bin/fxsound-linux")));
        assert!(is_old_program(Path::new(
            "/usr/bin/fxsound-linux (deleted)"
        )));
        assert!(is_old_program(Path::new(
            "/tmp/.mount_a/usr/bin/fxsound-linux"
        )));
        assert!(!is_old_program(Path::new("/usr/bin/tonelynx")));
        assert!(!is_old_program(Path::new("/usr/bin/fxsound-linux-tool")));
    }

    #[test]
    fn the_old_apps_devices_are_recognised() {
        assert!(is_device("fxsound_sink") && is_device("fxsound_mic"));
        assert!(!is_device("tonelynx_sink") && !is_device("alsa_output.usb"));
    }
}
