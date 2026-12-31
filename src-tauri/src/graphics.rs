//! How the window is drawn: with Mesa's software rasteriser (the default), or
//! on the GPU when the user turns that on in Settings.
//!
//! Software rendering always starts. The GPU path has aborted WebKitGTK at
//! startup on some systems ("Could not create default EGL display:
//! EGL_BAD_PARAMETER", 1.1.x and #516), which took the audio down with it.
//! So the GPU is opt-in, and every window built on it is guarded: a marker
//! file is written before the window starts and removed once the page reports
//! that it is drawing. If Tonelynx dies before that, the next launch finds the
//! marker, turns the option back off and says so in Settings. Otherwise a
//! broken GPU would leave Tonelynx unable to open even to undo the choice.
//!
//! The choice is made before Tauri starts: the environment variables only take
//! effect if they are set before the first EGL display is created.

use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Written before a GPU window is built, removed once it draws.
const PENDING: &str = "gpu-window.pending";

/// How long a window on the GPU gets to report that it draws. The page sends
/// `ui_ready` about 3 s after it mounts; a window open this long without it
/// never drew (its web process crashed, or the compositor wedged).
const GRACE: Duration = Duration::from_secs(20);

/// The GPU window this process is waiting on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wait {
    /// None armed, or the last one drew.
    Idle,
    /// Armed at this time, and not drawn yet.
    Since(Instant),
    /// It will never draw: its web process ended, or it stayed open past
    /// `GRACE` without drawing. The marker stays for the next launch.
    Failed,
}

impl Wait {
    /// A window is built on the GPU. A failure seen earlier in this run
    /// stands until a window actually draws.
    fn armed(self, now: Instant) -> Self {
        match self {
            Wait::Failed => Wait::Failed,
            _ => Wait::Since(now),
        }
    }

    /// The web process behind the window ended before it drew.
    fn web_process_died(self) -> Self {
        match self {
            Wait::Since(_) => Wait::Failed,
            other => other,
        }
    }

    /// The window is closed, or Tonelynx quits normally. Soon after the window
    /// opened, that is the user's choice, not a failure. A window that stayed
    /// open past `GRACE` without drawing failed, however Tonelynx ends after.
    fn settled(self, now: Instant) -> Self {
        match self {
            Wait::Since(at) if now.saturating_duration_since(at) >= GRACE => Wait::Failed,
            Wait::Since(_) => Wait::Idle,
            other => other,
        }
    }
}

static WAIT: Mutex<Wait> = Mutex::new(Wait::Idle);

fn update(change: impl FnOnce(Wait) -> Wait) -> Wait {
    let mut wait = WAIT.lock().unwrap_or_else(|e| e.into_inner());
    *wait = change(*wait);
    *wait
}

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
/// (`$XDG_CONFIG_HOME/io.github.raul909.tonelynx`, which snapd points inside the
/// snap). Needed before Tauri exists to read one setting.
pub fn config_dir() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
    Some(base.join("io.github.raul909.tonelynx"))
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
    update(|wait| wait.armed(Instant::now()));
    let armed = std::fs::create_dir_all(dir).and_then(|()| std::fs::write(dir.join(PENDING), b""));
    if let Err(e) = armed {
        log::warn!("Cannot write the GPU launch marker: {e}");
    }
}

/// Remove the marker. Run once the primary instance holds the lock, so an old
/// marker is read by one launch only.
pub fn disarm(config_dir: Option<&Path>) {
    if let Some(dir) = config_dir {
        let _ = std::fs::remove_file(dir.join(PENDING));
    }
}

/// The page reports that it draws (`ui_ready`): the GPU works here.
pub fn ready(config_dir: Option<&Path>) {
    update(|_| Wait::Idle);
    disarm(config_dir);
}

/// WebKit's web process for the window ended. Wry then leaves the window
/// blank with Tonelynx still running (#516 looked like this), so a quit from
/// the tray afterwards would otherwise pass for a normal one.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn web_process_died() {
    if update(Wait::web_process_died) == Wait::Failed {
        log::warn!("The window's web process ended before it drew on the GPU");
    }
}

/// The window was closed (Tonelynx may keep running in the tray), or Tonelynx
/// is quitting normally: clear the marker unless the window failed.
pub fn settle(config_dir: Option<&Path>) {
    if update(|wait| wait.settled(Instant::now())) == Wait::Failed {
        log::warn!("The window on the GPU never drew; the next launch draws in software");
    } else {
        disarm(config_dir);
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
    fn a_quick_quit_is_not_a_failure() {
        let t = Instant::now();
        let armed = Wait::Idle.armed(t);
        assert_eq!(armed, Wait::Since(t));
        assert_eq!(armed.settled(t + Duration::from_secs(2)), Wait::Idle);
    }

    #[test]
    fn a_window_that_never_draws_fails_however_tonelynx_ends() {
        let t = Instant::now();
        // Open past GRACE without ui_ready (a wedged compositor), then quit
        // from the tray or by a signal.
        assert_eq!(Wait::Since(t).settled(t + GRACE), Wait::Failed);
        // Its web process crashed (#516): blank window, then a quick quit.
        let died = Wait::Since(t).web_process_died();
        assert_eq!(died, Wait::Failed);
        assert_eq!(died.settled(t + Duration::from_secs(1)), Wait::Failed);
        // Reopening it from the tray doesn't forget that.
        assert_eq!(died.armed(t + GRACE), Wait::Failed);
    }

    #[test]
    fn a_window_that_drew_is_not_judged_again() {
        let t = Instant::now();
        assert_eq!(Wait::Idle.web_process_died(), Wait::Idle);
        assert_eq!(Wait::Idle.settled(t), Wait::Idle);
    }

    #[test]
    fn marker_round_trip() {
        let dir = std::env::temp_dir().join(format!("tonelynx-gpu-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("settings.json"), r#"{"gpu_rendering":true}"#).unwrap();
        assert!(gpu_wanted(&dir));

        let gpu = decide(None, true, false);
        arm(gpu, Some(&dir));
        assert!(dir.join(PENDING).exists());
        ready(Some(&dir));
        assert!(!dir.join(PENDING).exists());

        // Not guarded: software, or the user's own environment.
        arm(decide(None, false, false), Some(&dir));
        arm(decide(Some(false), false, false), Some(&dir));
        assert!(!dir.join(PENDING).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn deciding_leaves_the_marker_for_the_primary_instance() {
        let dir = std::env::temp_dir().join(format!("tonelynx-gpu-read-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(PENDING), b"").unwrap();
        apply(Some(&dir));
        assert!(dir.join(PENDING).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unreadable_settings_mean_software() {
        let dir = std::env::temp_dir().join(format!("tonelynx-gpu-bad-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(!gpu_wanted(&dir));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("settings.json"), "{not json").unwrap();
        assert!(!gpu_wanted(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
