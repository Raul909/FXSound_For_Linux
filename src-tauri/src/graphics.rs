//! How the window is drawn: with Mesa's software rasteriser (the default), or
//! on the GPU when the user turns that on in Settings.
//!
//! Software rendering always starts. The GPU path has aborted WebKitGTK at
//! startup on some systems ("Could not create default EGL display:
//! EGL_BAD_PARAMETER", 1.1.x and #516), which took the audio down with it.
//! So the GPU is opt-in, and every window built on it is guarded: a marker
//! file is written before the window starts and removed once the page reports
//! that it is drawing. If FXSound dies before that, the next launch finds the
//! marker, turns the option back off and says so in Settings. Otherwise a
//! broken GPU would leave FXSound unable to open even to undo the choice.
//!
//! The choice is made before Tauri starts: the environment variables only take
//! effect if they are set before the first EGL display is created.

use serde::Serialize;
use std::path::{Path, PathBuf};

/// Written before a GPU window is built, removed once it draws.
const PENDING: &str = "gpu-window.pending";

/// What this launch draws with, and why.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Choice {
    pub gpu: bool,
    /// `LIBGL_ALWAYS_SOFTWARE` was set by the user: their choice wins and the
    /// option in Settings has no effect.
    pub env_override: bool,
    /// The GPU was on, but the last window built with it never drew.
    pub previous_launch_failed: bool,
}

/// The app's config directory, as Tauri's `app_config_dir()` resolves it
/// (`$XDG_CONFIG_HOME/com.fxsound.linux`, which snapd points inside the
/// snap). Needed before Tauri exists to read one setting.
pub fn config_dir() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
    Some(base.join("com.fxsound.linux"))
}

/// Whether the saved settings ask for the GPU. Anything unreadable means no.
fn gpu_wanted(config_dir: &Path) -> bool {
    #[derive(serde::Deserialize)]
    struct Saved {
        #[serde(default)]
        gpu_rendering: bool,
    }
    std::fs::read_to_string(config_dir.join("settings.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<Saved>(&text).ok())
        .is_some_and(|saved| saved.gpu_rendering)
}

/// Pure decision, kept apart from the file and environment checks for tests.
fn decide(env_override: Option<bool>, wanted: bool, failed: bool) -> Choice {
    match env_override {
        Some(software) => Choice {
            gpu: !software,
            env_override: true,
            previous_launch_failed: false,
        },
        None => Choice {
            gpu: wanted && !failed,
            env_override: false,
            previous_launch_failed: wanted && failed,
        },
    }
}

/// Decide, and set up this process's environment for it. Must run before
/// Tauri starts.
pub fn apply(config_dir: Option<&Path>) -> Choice {
    let env_override = std::env::var_os("LIBGL_ALWAYS_SOFTWARE").map(|v| v != "0" && !v.is_empty());
    // Only read here: a second launch also gets this far before it finds the
    // running instance and exits, and must leave that instance's marker alone.
    // The primary instance removes it with `disarm` once it holds the lock.
    let failed = config_dir.is_some_and(|d| d.join(PENDING).exists());
    let choice = decide(env_override, config_dir.is_some_and(gpu_wanted), failed);

    if !choice.gpu {
        // Point Mesa at its software rasteriser (llvmpipe), so WebKitGTK's
        // startup EGL display can always be created, even with no working
        // GPU (1.1.3); keep accelerated compositing (1.1.2) and the DMABUF
        // renderer (1.1.1) off as further layers. Variables the user set are
        // left alone.
        for name in [
            "LIBGL_ALWAYS_SOFTWARE",
            "WEBKIT_DISABLE_COMPOSITING_MODE",
            "WEBKIT_DISABLE_DMABUF_RENDERER",
        ] {
            set_default(name);
        }
    } else if choice.env_override {
        // LIBGL_ALWAYS_SOFTWARE=0: as before, only Mesa's choice changes.
        set_default("WEBKIT_DISABLE_COMPOSITING_MODE");
        set_default("WEBKIT_DISABLE_DMABUF_RENDERER");
    }
    // On the GPU from Settings nothing is set: the DMABUF renderer is what
    // lets WebKit hand frames to the compositor without copying them through
    // the CPU.
    choice
}

fn set_default(name: &str) {
    if std::env::var_os(name).is_none() {
        std::env::set_var(name, "1");
    }
}

/// Before building a window on the GPU: write the marker that the next launch
/// looks for. An environment override is the user's own experiment and is not
/// guarded.
pub fn arm(choice: Choice, config_dir: Option<&Path>) {
    if !choice.gpu || choice.env_override {
        return;
    }
    let Some(dir) = config_dir else { return };
    let armed = std::fs::create_dir_all(dir).and_then(|()| std::fs::write(dir.join(PENDING), b""));
    if let Err(e) = armed {
        log::warn!("Cannot write the GPU launch marker: {e}");
    }
}

/// The window is drawing, or FXSound is quitting normally: either way the
/// GPU did not take it down. Also run once the primary instance holds the
/// lock, so an old marker is read by one launch only.
pub fn disarm(config_dir: Option<&Path>) {
    if let Some(dir) = config_dir {
        let _ = std::fs::remove_file(dir.join(PENDING));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn software_unless_asked() {
        let c = decide(None, false, false);
        assert!(!c.gpu && !c.env_override && !c.previous_launch_failed);
        assert!(decide(None, true, false).gpu);
    }

    #[test]
    fn a_window_that_never_drew_turns_the_gpu_off() {
        let c = decide(None, true, true);
        assert!(!c.gpu);
        assert!(c.previous_launch_failed);
        // A leftover marker means nothing if the GPU was not in use.
        assert!(!decide(None, false, true).previous_launch_failed);
    }

    #[test]
    fn the_environment_wins() {
        let c = decide(Some(false), false, false);
        assert!(c.gpu && c.env_override);
        let c = decide(Some(true), true, true);
        assert!(!c.gpu && c.env_override && !c.previous_launch_failed);
    }

    #[test]
    fn marker_round_trip() {
        let dir = std::env::temp_dir().join(format!("fxsound-gpu-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("settings.json"), r#"{"gpu_rendering":true}"#).unwrap();
        assert!(gpu_wanted(&dir));

        let gpu = decide(None, true, false);
        arm(gpu, Some(&dir));
        assert!(dir.join(PENDING).exists());
        disarm(Some(&dir));
        assert!(!dir.join(PENDING).exists());

        // Not guarded: software, or the user's own environment.
        arm(decide(None, false, false), Some(&dir));
        arm(decide(Some(false), false, false), Some(&dir));
        assert!(!dir.join(PENDING).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn deciding_leaves_the_marker_for_the_primary_instance() {
        let dir = std::env::temp_dir().join(format!("fxsound-gpu-read-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(PENDING), b"").unwrap();
        apply(Some(&dir));
        assert!(dir.join(PENDING).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unreadable_settings_mean_software() {
        let dir = std::env::temp_dir().join(format!("fxsound-gpu-bad-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(!gpu_wanted(&dir));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("settings.json"), "{not json").unwrap();
        assert!(!gpu_wanted(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
