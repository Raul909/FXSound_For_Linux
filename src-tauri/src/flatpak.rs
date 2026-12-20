//! Running as a Flatpak (#534). Flatpak sets `FLATPAK_ID` for every app it
//! runs; outside one nothing here changes anything.
//!
//! The sandbox gives each run its own private `$XDG_RUNTIME_DIR`, except for
//! `$XDG_RUNTIME_DIR/app/$FLATPAK_ID`, which every run of the app shares and
//! the host sees at the same path. Whatever another FXSound, or the desktop's
//! panel, has to find goes there: the single-instance socket and the tray
//! icon's image files.
use std::ffi::OsString;
use std::path::PathBuf;

/// The app's ID, when FXSound runs as a Flatpak.
pub fn app_id() -> Option<String> {
    std::env::var("FLATPAK_ID").ok().filter(|id| !id.is_empty())
}

/// The runtime directory shared by every run of the app, if this is a
/// Flatpak and it exists.
pub fn shared_runtime_dir() -> Option<PathBuf> {
    shared_dir(app_id(), std::env::var_os("XDG_RUNTIME_DIR")).filter(|dir| dir.is_dir())
}

fn shared_dir(app_id: Option<String>, runtime_dir: Option<OsString>) -> Option<PathBuf> {
    let runtime = PathBuf::from(runtime_dir?);
    // An ID with a path separator would leave the directory; flatpak never
    // sets one, so treat it as no Flatpak at all.
    let id = app_id.filter(|id| !id.contains('/') && id != "." && id != "..")?;
    runtime.is_absolute().then(|| runtime.join("app").join(id))
}

/// The command a desktop entry outside the sandbox uses to start FXSound.
pub fn launch_command(app_id: &str) -> String {
    format!("flatpak run --command=fxsound-linux {app_id}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_dir_is_the_apps_folder_in_the_runtime_dir() {
        assert_eq!(
            shared_dir(
                Some("com.fxsound.linux".into()),
                Some("/run/user/1000".into())
            ),
            Some(PathBuf::from("/run/user/1000/app/com.fxsound.linux"))
        );
    }

    #[test]
    fn no_shared_dir_outside_flatpak_or_with_odd_values() {
        assert_eq!(shared_dir(None, Some("/run/user/1000".into())), None);
        assert_eq!(shared_dir(Some("com.fxsound.linux".into()), None), None);
        assert_eq!(
            shared_dir(Some("com.fxsound.linux".into()), Some("relative".into())),
            None
        );
        assert_eq!(
            shared_dir(Some("../etc".into()), Some("/run/user/1000".into())),
            None
        );
        assert_eq!(
            shared_dir(Some("..".into()), Some("/run/user/1000".into())),
            None
        );
    }

    #[test]
    fn launch_command_runs_the_app_through_flatpak() {
        assert_eq!(
            launch_command("com.fxsound.linux"),
            "flatpak run --command=fxsound-linux com.fxsound.linux"
        );
    }
}
