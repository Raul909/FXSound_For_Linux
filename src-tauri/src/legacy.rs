//! The hand-over from FXSound for Linux, this app's name up to 1.7.1.
//!
//! Tonelynx takes over the old app's settings, presets and "Start at login",
//! and asks a copy that is still running to quit: two of them would both
//! process the sound. Each step runs on every start and has nothing left to do
//! after the first. The old settings stay where they are.
//!
//! A snap can reach none of this; there, a configuration file (Settings →
//! Export…, Import…) carries the setup over.

use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::pulse::in_snap;
use crate::{autostart, graphics};

const IDENTIFIER: &str = "com.fxsound.linux";
const PROGRAM: &str = "fxsound-linux";

/// How it introduces itself to the audio server, and its devices there.
pub const APP_NAME: &str = "FXSound";
pub const SINK: &str = "fxsound_sink";
pub const MIC_SINK: &str = "fxsound_mic_sink";
pub const MIC_SOURCE: &str = "fxsound_mic";

/// How its preset and configuration files name their format. They are still
/// read; new files carry the new name.
pub const PRESET_FORMAT: &str = "fxsound-linux-preset";
pub const CONFIG_FORMAT: &str = "fxsound-linux-config";

/// How long a running copy gets to restore the system's sound and exit. Its
/// own shutdown takes at most 5 s.
const QUIT_TIMEOUT: Duration = Duration::from_secs(6);

/// Whether an audio device is the old app's.
pub fn is_device(name: &str) -> bool {
    [SINK, MIC_SINK, MIC_SOURCE].contains(&name)
}

/// Take over from the old app. Returns whether its settings were taken over.
/// Must run once this is the only running copy (instance.rs), and before the
/// settings are first read.
pub fn take_over(config_dir: Option<&Path>) -> bool {
    if in_snap() {
        return false;
    }
    // First, because the old app saves its settings on the way out.
    stop_running_copies();
    move_autostart();
    config_dir.is_some_and(take_over_settings)
}

fn settings_file(config_dir: &Path) -> PathBuf {
    config_dir.join("settings.json")
}

/// Copy the old settings, unless there are new ones already.
fn take_over_settings(new: &Path) -> bool {
    let Some(old) = new.parent().map(|configs| configs.join(IDENTIFIER)) else {
        return false;
    };
    if !settings_file(&old).exists() || settings_file(new).exists() {
        return false;
    }
    match copy_settings(&old, new) {
        Ok(()) => true,
        Err(e) => {
            eprintln!("Could not take over the settings in {}: {e}", old.display());
            false
        }
    }
}

fn copy_settings(old: &Path, new: &Path) -> io::Result<()> {
    std::fs::create_dir_all(new)?;
    // Present if the old app's last window on the GPU never drew: this one
    // must not try the GPU again then.
    let _ = std::fs::copy(old.join(graphics::PENDING), new.join(graphics::PENDING));
    // Written beside the final file and renamed, so an interrupted copy is
    // never mistaken for the settings.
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
        assert!(!take_over_settings(&new), "nothing to take over");

        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(settings_file(&old), "old").unwrap();
        assert!(take_over_settings(&new));
        assert_eq!(std::fs::read_to_string(settings_file(&new)).unwrap(), "old");
        assert!(settings_file(&old).exists(), "the old settings stay");
        assert!(!new.join(graphics::PENDING).exists());

        std::fs::write(settings_file(&new), "changed since").unwrap();
        assert!(!take_over_settings(&new), "only once");
        assert_eq!(
            std::fs::read_to_string(settings_file(&new)).unwrap(),
            "changed since"
        );
        std::fs::remove_dir_all(configs).unwrap();
    }

    #[test]
    fn a_gpu_failure_is_taken_over_too() {
        let configs = configs("take-over-gpu");
        let (old, new) = (configs.join(IDENTIFIER), configs.join("new"));
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(settings_file(&old), "{}").unwrap();
        std::fs::write(old.join(graphics::PENDING), "").unwrap();
        assert!(take_over_settings(&new));
        assert!(new.join(graphics::PENDING).exists());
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
