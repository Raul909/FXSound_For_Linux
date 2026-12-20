//! The Background portal: how a Flatpak asks the desktop to start it at
//! login (`org.freedesktop.portal.Background.RequestBackground`).
//!
//! The portal writes the autostart entry itself, outside the sandbox, so the
//! app needs no access to `~/.config/autostart`. GNOME and KDE provide it;
//! sway, Hyprland, Xfce, Cinnamon and others don't, and the call then fails
//! as `Unavailable` (see autostart.rs for what happens instead).
//!
//! Portal calls answer in two steps: the method returns a request object at
//! once, and the result comes later as that object's `Response` signal, after
//! the desktop has perhaps asked the user. The call runs on a thread of its
//! own with its own GLib main context, so the window's main loop never waits.

// Elsewhere (macOS, for `cargo test`) only the tests use the helpers.
#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

/// The outcome of a request the desktop answered.
#[derive(Debug, PartialEq, Eq)]
pub struct Granted {
    /// Whether the desktop lets the app run in the background.
    pub background: bool,
    /// Whether the app will now start at login.
    pub autostart: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    /// No Background portal on this desktop (or no portal service at all).
    Unavailable(String),
    /// The user said no, or closed the desktop's question.
    Denied,
    /// Anything else.
    Failed(String),
}

/// How long the desktop has to answer, including the user reading a question.
#[cfg(target_os = "linux")]
const ANSWER_TIMEOUT_SECS: u32 = 180;

/// Ask the desktop to start (`autostart`) or stop starting the app at login,
/// running `commandline` (inside the sandbox) with the given reason. Blocks
/// until the desktop answers.
#[cfg(target_os = "linux")]
pub fn request_background(
    autostart: bool,
    commandline: &[&str],
    reason: &str,
) -> Result<Granted, Error> {
    let commandline: Vec<String> = commandline.iter().map(|s| s.to_string()).collect();
    let reason = reason.to_string();
    std::thread::Builder::new()
        .name("background-portal".into())
        .spawn(move || {
            let context = gtk::glib::MainContext::new();
            context
                .with_thread_default(|| request_on(&context, autostart, &commandline, &reason))
                .unwrap_or_else(|e| Err(Error::Failed(e.to_string())))
        })
        .map_err(|e| Error::Failed(e.to_string()))?
        .join()
        .unwrap_or_else(|_| Err(Error::Failed("the portal request panicked".into())))
}

#[cfg(not(target_os = "linux"))]
pub fn request_background(
    _autostart: bool,
    _commandline: &[&str],
    _reason: &str,
) -> Result<Granted, Error> {
    Err(Error::Unavailable("no portals on this system".into()))
}

#[cfg(target_os = "linux")]
fn request_on(
    context: &gtk::glib::MainContext,
    autostart: bool,
    commandline: &[String],
    reason: &str,
) -> Result<Granted, Error> {
    use gtk::gio;
    use gtk::glib::{self, VariantDict};
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    let bus = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE)
        .map_err(|e| Error::Unavailable(e.to_string()))?;
    let unique_name = bus
        .unique_name()
        .ok_or_else(|| Error::Failed("no name on the session bus".into()))?;
    let token = handle_token();
    let request_path = request_path(&unique_name, &token);

    // Listen before asking: a quick answer could otherwise come first.
    let answer: Rc<RefCell<Option<(u32, glib::Variant)>>> = Rc::default();
    let subscription = {
        let answer = answer.clone();
        bus.signal_subscribe(
            Some("org.freedesktop.portal.Desktop"),
            Some("org.freedesktop.portal.Request"),
            Some("Response"),
            Some(&request_path),
            None,
            gio::DBusSignalFlags::NONE,
            move |_, _, _, _, _, parameters| {
                if let Some(response) = parse_response(parameters) {
                    *answer.borrow_mut() = Some(response);
                }
            },
        )
    };
    let unsubscribe = || bus.signal_unsubscribe(subscription);

    let call = bus.call_sync(
        Some("org.freedesktop.portal.Desktop"),
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.Background",
        "RequestBackground",
        Some(&request_parameters(&token, reason, autostart, commandline)),
        glib::VariantTy::new("(o)").ok(),
        gio::DBusCallFlags::NONE,
        30_000,
        gio::Cancellable::NONE,
    );
    if let Err(e) = call {
        unsubscribe();
        let message = e.message().to_string();
        return Err(if portal_missing(&message) {
            Error::Unavailable(message)
        } else {
            Error::Failed(message)
        });
    }

    // A timeout source wakes the loop below even if no answer ever comes.
    let timed_out = Arc::new(AtomicBool::new(false));
    let timeout = {
        let timed_out = timed_out.clone();
        let source = glib::timeout_source_new_seconds(
            ANSWER_TIMEOUT_SECS,
            None,
            glib::Priority::DEFAULT,
            move || {
                timed_out.store(true, Ordering::Relaxed);
                glib::ControlFlow::Break
            },
        );
        source.attach(Some(context));
        source
    };
    while answer.borrow().is_none() && !timed_out.load(Ordering::Relaxed) {
        context.iteration(true);
    }
    timeout.destroy();
    unsubscribe();

    let Some((code, results)) = answer.take() else {
        return Err(Error::Failed("the desktop did not answer".into()));
    };
    let results = VariantDict::new(Some(&results));
    let flag = |key: &str| {
        results
            .lookup_value(key, Some(glib::VariantTy::BOOLEAN))
            .and_then(|v| v.get::<bool>())
            .unwrap_or(false)
    };
    outcome(code, flag("background"), flag("autostart"))
}

/// `Response(u response, a{sv} results)`. Not `get::<(u32, Variant)>()`:
/// that expects the results boxed as `v` and never matches.
#[cfg(target_os = "linux")]
fn parse_response(parameters: &gtk::glib::Variant) -> Option<(u32, gtk::glib::Variant)> {
    use gtk::glib::VariantTy;
    if parameters.type_() != VariantTy::new("(ua{sv})").ok()? {
        return None;
    }
    let code = parameters.child_value(0).get::<u32>()?;
    Some((code, parameters.child_value(1)))
}

/// `RequestBackground(s parent_window, a{sv} options)`. The options must be
/// the dictionary itself: a tuple holding a `Variant` would box it as `v`,
/// and the portal refuses `(sv)`.
#[cfg(target_os = "linux")]
fn request_parameters(
    token: &str,
    reason: &str,
    autostart: bool,
    commandline: &[String],
) -> gtk::glib::Variant {
    use gtk::glib::{ToVariant, Variant, VariantDict};
    let options = VariantDict::new(None);
    options.insert("handle_token", token);
    options.insert("reason", reason);
    options.insert("autostart", autostart);
    options.insert("commandline", commandline.to_vec());
    options.insert("dbus-activatable", false);
    // No parent window: the desktop's question, if any, isn't attached to it.
    Variant::tuple_from_iter(["".to_variant(), options.end()])
}

/// What a `Response` means. 0 is success, 1 the user cancelling, 2 anything
/// else; a success that refuses the background means the user said no.
fn outcome(code: u32, background: bool, autostart: bool) -> Result<Granted, Error> {
    match code {
        0 if !background && !autostart => Err(Error::Denied),
        0 => Ok(Granted {
            background,
            autostart,
        }),
        1 => Err(Error::Denied),
        _ => Err(Error::Failed(format!("the portal answered {code}"))),
    }
}

/// GDBus puts the D-Bus error's name at the start of its message. These
/// names mean nothing answers for the Background portal here.
fn portal_missing(message: &str) -> bool {
    const MISSING: [&str; 4] = [
        "ServiceUnknown",
        "UnknownMethod",
        "UnknownInterface",
        "UnknownObject",
    ];
    message
        .strip_prefix("GDBus.Error:org.freedesktop.DBus.Error.")
        .is_some_and(|rest| MISSING.iter().any(|name| rest.starts_with(name)))
}

/// A token for the request object's path, unique to this process.
fn handle_token() -> String {
    use std::sync::atomic::{AtomicU32, Ordering};
    static NEXT: AtomicU32 = AtomicU32::new(0);
    format!(
        "fxsound_{}_{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )
}

/// Where the portal puts the request object: the caller's unique bus name
/// without its `:` and with `.` as `_`, then the token.
fn request_path(unique_name: &str, token: &str) -> String {
    let sender = unique_name.trim_start_matches(':').replace('.', "_");
    format!("/org/freedesktop/portal/desktop/request/{sender}/{token}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_path_follows_the_portal_spec() {
        assert_eq!(
            request_path(":1.42", "fxsound_7_0"),
            "/org/freedesktop/portal/desktop/request/1_42/fxsound_7_0"
        );
    }

    #[test]
    fn tokens_differ_and_are_valid_path_elements() {
        let (a, b) = (handle_token(), handle_token());
        assert_ne!(a, b);
        assert!(a.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
    }

    #[test]
    fn a_missing_portal_is_told_from_other_errors() {
        assert!(portal_missing(
            "GDBus.Error:org.freedesktop.DBus.Error.UnknownMethod: No such interface \
             “org.freedesktop.portal.Background” on object at path /org/freedesktop/portal/desktop"
        ));
        assert!(portal_missing(
            "GDBus.Error:org.freedesktop.DBus.Error.ServiceUnknown: The name is not activatable"
        ));
        assert!(!portal_missing(
            "GDBus.Error:org.freedesktop.DBus.Error.AccessDenied: no"
        ));
        assert!(!portal_missing("Timeout was reached"));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_request_has_the_portals_signature() {
        use gtk::glib::{VariantDict, VariantTy};
        let params = request_parameters(
            "fxsound_1_0",
            "why",
            true,
            &["fxsound-linux".into(), "--background".into()],
        );
        assert_eq!(params.type_(), VariantTy::new("(sa{sv})").unwrap());
        let options = VariantDict::new(Some(&params.child_value(1)));
        assert_eq!(
            options
                .lookup_value("commandline", Some(VariantTy::STRING_ARRAY))
                .and_then(|v| v.get::<Vec<String>>()),
            Some(vec![
                "fxsound-linux".to_string(),
                "--background".to_string()
            ])
        );
        assert_eq!(
            options
                .lookup_value("autostart", Some(VariantTy::BOOLEAN))
                .and_then(|v| v.get::<bool>()),
            Some(true)
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_response_is_read_as_the_portal_sends_it() {
        use gtk::glib::{ToVariant, Variant, VariantDict};
        let results = VariantDict::new(None);
        results.insert("background", true);
        results.insert("autostart", true);
        let signal = Variant::tuple_from_iter([0u32.to_variant(), results.end()]);
        let (code, results) = parse_response(&signal).expect("a (ua{sv}) response");
        assert_eq!(code, 0);
        assert_eq!(
            VariantDict::new(Some(&results))
                .lookup_value("autostart", None)
                .and_then(|v| v.get::<bool>()),
            Some(true)
        );
        assert_eq!(parse_response(&(0u32, "x").to_variant()), None);
    }

    #[test]
    fn responses_mean_what_the_spec_says() {
        assert_eq!(
            outcome(0, true, true),
            Ok(Granted {
                background: true,
                autostart: true
            })
        );
        // Turning autostart off: allowed to run, not started at login.
        assert_eq!(
            outcome(0, true, false),
            Ok(Granted {
                background: true,
                autostart: false
            })
        );
        assert_eq!(outcome(0, false, false), Err(Error::Denied));
        assert_eq!(outcome(1, false, false), Err(Error::Denied));
        assert!(matches!(outcome(2, false, false), Err(Error::Failed(_))));
    }
}
