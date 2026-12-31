//! Your microphone, cleaned up: a virtual "Tonelynx Microphone" input.
//!
//! ```text
//!   your mic ──record──▶ VoiceProcessor ──play──▶ Tonelynx mic feed ──monitor──▶ remap ──▶ "Tonelynx Microphone"
//!                                                  (internal sink)                          ◀── calls, recorders
//! ```
//!
//! An audio server has no device that one program writes into and others
//! record from, except a sink's monitor; `module-remap-source` gives that
//! monitor a microphone's name and class, so apps list it as a microphone and
//! not as "Monitor of …". Tonelynx then makes it the default input, so calls
//! use it without any setup, and puts the previous default back when the
//! microphone is switched off or Tonelynx quits. The internal sink is never
//! offered as an output (see `pulse::is_output_candidate`).
//!
//! It runs beside the output routing, on its own thread and its own
//! connection, with the same rules (see pulse.rs): one thread owns everything
//! PulseAudio, every wait is bounded, both streams are `DONT_MOVE`, leftovers
//! from a crash are cleaned up on start, and a lost server is reconnected
//! with backoff. A microphone problem never touches the sound you hear.

use crate::legacy;
use crate::pulse::{client_proplist, in_snap, is_access_denied, APP_NAME};
use crate::voice::{NoiseMode, VoiceLevels, VoiceProcessor, VOICE_RATE};
use libpulse_binding as pulse;
use pulse::callbacks::ListResult;
use pulse::context::subscribe::{Facility, InterestMaskSet};
use pulse::context::{Context, FlagSet as ContextFlags, State as ContextState};
use pulse::def::BufferAttr;
use pulse::mainloop::standard::Mainloop;
use pulse::proplist::Proplist;
use pulse::sample::{Format, Spec};
use pulse::stream::{FlagSet as StreamFlags, PeekResult, SeekMode, State as StreamState, Stream};
use pulse::time::MicroSeconds;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// The internal sink Tonelynx plays the processed voice into.
pub const MIC_SINK: &str = "tonelynx_mic_sink";
/// The microphone apps record from.
pub const MIC_SOURCE: &str = "tonelynx_mic";
const MIC_SINK_DESCRIPTION: &str = "Tonelynx Microphone feed";
const MIC_SOURCE_DESCRIPTION: &str = "Tonelynx Microphone";

const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(3);
const POLL_INTERVAL: Duration = Duration::from_millis(10);
/// Small buffers: a voice on a call must not lag. With the processor's 20 ms
/// this keeps the added delay around 50 ms.
const CAPTURE_FRAGMENT_MS: u32 = 10;
const FEED_TARGET_MS: u32 = 20;
/// The mic and the internal sink can run on different clocks; skip ahead if
/// the feed's queue keeps growing past this.
const QUEUE_LIMIT_MS: u64 = 80;
const QUEUE_CHECK_INTERVAL: Duration = Duration::from_millis(500);
const QUEUE_SETTLE_TIME: Duration = Duration::from_secs(3);
const QUEUE_STRIKES: u8 = 3;
const MAX_REASSERTS: usize = 3;
const REASSERT_WINDOW: Duration = Duration::from_secs(30);
/// With no microphone plugged in, look again this often (a plugged-in one
/// is also noticed at once, from the server's events).
const NO_INPUT_RETRY: Duration = Duration::from_secs(2);
/// Newer PipeWire takes a moment to report a default Tonelynx just set; until
/// then the old default is not the user picking another microphone.
const DEFAULT_SETTLE: Duration = Duration::from_secs(2);
/// A crash's leftover is removed in this many tries before giving up.
const CLEANUP_TRIES: u32 = 4;

/// A microphone Tonelynx can record from.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct AudioSource {
    pub name: String,
    pub description: String,
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum MicState {
    Starting,
    Running,
    Error,
}

/// The microphone's routing, as the window shows it.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct MicStatus {
    pub state: MicState,
    pub message: Option<String>,
    pub hint: Option<String>,
    /// Real microphones; never Tonelynx's own, never monitors.
    pub devices: Vec<AudioSource>,
    /// The microphone being processed.
    pub input: Option<String>,
    /// The one the user chose, in Tonelynx or the system settings.
    pub preferred: Option<String>,
}

impl MicStatus {
    fn starting(preferred: Option<String>) -> Self {
        Self {
            state: MicState::Starting,
            message: None,
            hint: None,
            devices: Vec::new(),
            input: None,
            preferred,
        }
    }
}

/// How the voice is processed.
#[derive(Clone, Copy, Debug)]
pub struct VoiceConfig {
    pub mode: NoiseMode,
    pub auto_gain: bool,
    /// "Hear yourself": also play the processed voice on the output.
    pub monitor: bool,
}

enum Command {
    Voice(VoiceConfig),
    SetInput(Option<String>),
    Shutdown,
}

/// Set as a microphone thread ends: `Err` names what it could not undo.
/// Any number of callers can wait for it, none holding a lock meanwhile.
#[derive(Default)]
struct Ended {
    result: Mutex<Option<Result<(), String>>>,
    cond: Condvar,
}

impl Ended {
    /// The first result counts.
    fn set(&self, result: Result<(), String>) {
        let mut slot = self.result.lock().unwrap_or_else(|e| e.into_inner());
        if slot.is_none() {
            *slot = Some(result);
        }
        self.cond.notify_all();
    }

    fn wait(&self, timeout: Duration) -> Option<Result<(), String>> {
        let slot = self.result.lock().unwrap_or_else(|e| e.into_inner());
        let (slot, _) = self
            .cond
            .wait_timeout_while(slot, timeout, |r| r.is_none())
            .unwrap_or_else(|e| e.into_inner());
        slot.clone()
    }
}

/// Marks the thread ended however it returns (a result set before wins).
struct EndGuard(Arc<Ended>);

impl Drop for EndGuard {
    fn drop(&mut self) {
        self.0.set(Ok(()));
    }
}

/// How `MicService::shutdown` went.
#[derive(Debug, PartialEq, Eq)]
pub enum Stop {
    /// Stopped, and the system has its microphone back.
    Done,
    /// Stopped, but something could not be undone (logged).
    Incomplete,
    /// Still stopping when the wait ran out. Keep the handle and call
    /// `shutdown` again; don't start another service until it says so.
    Pending,
}

/// Handle to the microphone thread. Dropping it without `shutdown` leaves the
/// thread running; `shutdown` restores the system's microphone.
pub struct MicService {
    commands: Sender<Command>,
    status: Arc<Mutex<MicStatus>>,
    thread: Mutex<Option<std::thread::JoinHandle<()>>>,
    ended: Arc<Ended>,
    /// Shutdown already asked for.
    asked: AtomicBool,
}

impl MicService {
    pub fn start(
        voice: VoiceConfig,
        preferred: Option<String>,
        levels: Arc<VoiceLevels>,
        on_change: impl Fn(&MicStatus) + Send + 'static,
    ) -> Self {
        let (commands, rx) = mpsc::channel();
        let status = Arc::new(Mutex::new(MicStatus::starting(preferred.clone())));
        let publisher = Publisher {
            status: Arc::clone(&status),
            on_change: Box::new(on_change),
        };
        let ended = Arc::new(Ended::default());
        let guard = EndGuard(Arc::clone(&ended));
        let thread = std::thread::Builder::new()
            .name("tonelynx-mic".into())
            .spawn(move || service_thread(rx, voice, preferred, levels, publisher, guard))
            .expect("failed to spawn the microphone thread");
        Self {
            commands,
            status,
            thread: Mutex::new(Some(thread)),
            ended,
            asked: AtomicBool::new(false),
        }
    }

    /// A crash can leave the Tonelynx Microphone behind with nothing feeding
    /// it, also when the microphone is now switched off. This removes it
    /// (the server then picks another default if it was the default), records
    /// nothing, retries a few times if the server refuses, and ends.
    /// `shutdown` reports how it went; start no service before it has, as
    /// both would work on the same devices. `None` if no thread could start.
    pub fn remove_leftovers() -> Option<Self> {
        let (commands, rx) = mpsc::channel::<Command>();
        let ended = Arc::new(Ended::default());
        let guard = EndGuard(Arc::clone(&ended));
        let spawned = std::thread::Builder::new()
            .name("tonelynx-mic-cleanup".into())
            .spawn(move || {
                let mut wait = Duration::from_secs(1);
                for attempt in 1..=CLEANUP_TRIES {
                    let result = clean_up_leftovers();
                    let Err(e) = result else {
                        guard.0.set(Ok(()));
                        return;
                    };
                    log::warn!(
                        "Could not remove a leftover Tonelynx Microphone (try {attempt}): {e}"
                    );
                    if attempt == CLEANUP_TRIES {
                        guard.0.set(Err(e));
                        return;
                    }
                    match rx.recv_timeout(wait) {
                        Ok(Command::Shutdown) | Err(RecvTimeoutError::Disconnected) => {
                            guard.0.set(Err(e));
                            return;
                        }
                        Ok(_) | Err(RecvTimeoutError::Timeout) => {}
                    }
                    wait *= 2;
                }
            });
        match spawned {
            Ok(thread) => Some(Self {
                commands,
                status: Arc::new(Mutex::new(MicStatus::starting(None))),
                thread: Mutex::new(Some(thread)),
                ended,
                asked: AtomicBool::new(false),
            }),
            Err(e) => {
                log::warn!("Could not check for a leftover Tonelynx Microphone: {e}");
                None
            }
        }
    }

    pub fn status(&self) -> MicStatus {
        self.status
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn set_voice(&self, voice: VoiceConfig) {
        let _ = self.commands.send(Command::Voice(voice));
    }

    pub fn set_input(&self, source: Option<String>) {
        let _ = self.commands.send(Command::SetInput(source));
    }

    /// Put the system's microphone back and stop. Waits at most `timeout`
    /// (zero just checks); after `Pending`, call `shutdown` or `finished`
    /// again to keep waiting.
    pub fn shutdown(&self, timeout: Duration) -> Stop {
        if !self.asked.swap(true, Ordering::SeqCst) {
            // Fails only if the thread has already ended; it set `ended`.
            let _ = self.commands.send(Command::Shutdown);
        }
        self.finished(timeout)
    }

    /// How it ended, waiting at most `timeout`, without asking it to stop (a
    /// leftover cleanup keeps retrying meanwhile). Holds no lock while it
    /// waits, so several callers can ask at once.
    pub fn finished(&self, timeout: Duration) -> Stop {
        let Some(result) = self.ended.wait(timeout) else {
            if !timeout.is_zero() {
                log::warn!("The microphone is still switching off");
            }
            return Stop::Pending;
        };
        let handle = self.thread.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(handle) = handle {
            let _ = handle.join();
        }
        match result {
            Ok(()) => Stop::Done,
            Err(e) => {
                log::warn!("Switching the microphone off was incomplete: {e}");
                Stop::Incomplete
            }
        }
    }
}

struct Publisher {
    status: Arc<Mutex<MicStatus>>,
    on_change: Box<dyn Fn(&MicStatus) + Send>,
}

impl Publisher {
    fn update(&self, change: impl FnOnce(&mut MicStatus)) {
        let snapshot = {
            let mut status = self.status.lock().unwrap_or_else(|e| e.into_inner());
            let mut next = status.clone();
            change(&mut next);
            if next == *status {
                return;
            }
            *status = next.clone();
            next
        };
        (self.on_change)(&snapshot);
    }

    fn error(&self, reason: &str) {
        log::warn!("Microphone unavailable: {reason}");
        let message = user_message(reason).to_string();
        let hint = user_hint(reason).map(str::to_string);
        self.update(|s| {
            s.state = MicState::Error;
            s.message = Some(message);
            s.hint = hint;
        });
    }
}

enum End {
    Shutdown,
    Lost(String),
}

/// Connect, remove a crash's leftover Tonelynx Microphone, disconnect.
fn clean_up_leftovers() -> Result<(), String> {
    std::panic::catch_unwind(|| {
        let mut session = MicSession::connect(
            VoiceConfig {
                mode: NoiseMode::Off,
                auto_gain: false,
                monitor: false,
            },
            None,
            Arc::new(VoiceLevels::default()),
        )?;
        let removed = session.remove_leftovers();
        let _ = session.close();
        removed
    })
    .unwrap_or_else(|_| Err("internal error while removing a leftover Tonelynx Microphone".into()))
}

fn service_thread(
    rx: Receiver<Command>,
    mut voice: VoiceConfig,
    mut preferred: Option<String>,
    levels: Arc<VoiceLevels>,
    publisher: Publisher,
    ended: EndGuard,
) {
    let mut retry = Duration::from_millis(500);
    // What a failed setup, a lost session or a crash may have left behind;
    // removed before reporting a shutdown as done.
    let mut unresolved: Option<String> = None;
    // A default that couldn't be given back: a later scan can't fix that.
    let mut restore_failed: Option<String> = None;
    loop {
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let mut session = MicSession::open(
                voice,
                preferred.clone(),
                Arc::clone(&levels),
                &mut unresolved,
            )?;
            publisher.update(|s| session.describe(s));
            log::info!(
                "Processing the microphone {} into {MIC_SOURCE}",
                session.input
            );
            let end = session.run(&rx, &publisher);
            preferred = session.preferred.clone();
            voice = session.voice;
            let closed = session.close();
            Ok::<_, String>((end, closed, session.restore_error.take()))
        }));
        levels.reset();

        match outcome {
            Ok(Ok((End::Shutdown, closed, _))) => {
                ended.0.set(closed);
                return;
            }
            Ok(Ok((End::Lost(reason), closed, restore))) => {
                unresolved = closed.err();
                restore_failed = restore.or(restore_failed);
                publisher.error(&reason);
                retry = Duration::from_millis(500);
            }
            Ok(Err(reason)) => publisher.error(&reason),
            Err(_) => {
                // The session was dropped without closing: its devices stay.
                unresolved = Some("the microphone thread hit an internal error".into());
                publisher.error("the microphone thread hit an internal error");
            }
        }

        match rx.recv_timeout(retry) {
            Ok(Command::Shutdown) => {
                let cleaned = match unresolved.take() {
                    Some(_) => clean_up_leftovers(),
                    None => Ok(()),
                };
                ended
                    .0
                    .set(cleaned.and(restore_failed.take().map_or(Ok(()), Err)));
                return;
            }
            Ok(Command::SetInput(source)) => preferred = source,
            Ok(Command::Voice(v)) => voice = v,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        retry = (retry * 2).min(Duration::from_secs(10));
    }
}

#[derive(Clone, Debug)]
struct SourceEntry {
    name: String,
    description: String,
    owner_module: Option<u32>,
    /// Set for a sink's monitor.
    monitor_of: Option<u32>,
    priority: i64,
}

struct ServerSnapshot {
    default_source: Option<String>,
    is_pipewire: bool,
}

fn mono_spec() -> Spec {
    Spec {
        format: Format::F32le,
        channels: 1,
        rate: VOICE_RATE,
    }
}

fn bytes_for_ms(ms: u32) -> u32 {
    VOICE_RATE / 1000 * ms * 4
}

struct MicSession {
    // Drop order: streams, then the context, then the main loop (pulse.rs).
    capture: Option<Stream>,
    feed: Option<Stream>,
    monitor: Option<Stream>,
    context: Context,
    mainloop: Mainloop,

    changed: Rc<Cell<bool>>,
    is_pipewire: bool,
    sink_module: Option<u32>,
    source_module: Option<u32>,

    /// The microphone being recorded; empty while none is plugged in.
    input: String,
    preferred: Option<String>,
    original_default: Option<String>,
    /// The default microphone to give back when Tonelynx stops: the one from
    /// before Tonelynx, or the one the user picked in the system settings
    /// since. Never one picked only in Tonelynx (that is just what it records).
    restore_to: Option<String>,
    devices: Vec<AudioSource>,
    reasserts: Vec<Instant>,
    /// After a failed capture: not before then.
    input_retry_at: Option<Instant>,
    /// With no microphone plugged in: look again then.
    no_input_until: Option<Instant>,
    /// Why the microphone in use can't be recorded, while it is retried.
    capture_error: Option<String>,
    /// Tonelynx made itself the default and the server hasn't said so yet:
    /// until when, and the default it may still report meanwhile.
    stale_default: Option<(Instant, Option<String>)>,
    /// Why the default couldn't be given back on close, if it couldn't.
    restore_error: Option<String>,

    voice: VoiceConfig,
    processor: VoiceProcessor,
    levels: Arc<VoiceLevels>,

    skip_bytes: usize,
    next_queue_check: Instant,
    queue_requested: bool,
    queue_answered: Rc<Cell<bool>>,
    queue_strikes: u8,
    queue_last_ms: u64,

    samples_in: Vec<f32>,
    samples_out: Vec<f32>,
    bytes_out: Vec<u8>,
}

impl MicSession {
    /// Set up the Tonelynx Microphone. On failure, `unresolved` says what the
    /// rollback could not remove; on success, it is cleared (setting up
    /// removes any leftovers first).
    fn open(
        voice: VoiceConfig,
        preferred: Option<String>,
        levels: Arc<VoiceLevels>,
        unresolved: &mut Option<String>,
    ) -> Result<Self, String> {
        let mut session = Self::connect(voice, preferred, levels)?;
        if let Err(e) = session.set_up() {
            // Whatever failed (even removing a crash's leftovers), a scan
            // must confirm nothing is left before a shutdown reports done.
            *unresolved = Some(session.close().err().unwrap_or_else(|| e.clone()));
            return Err(e);
        }
        *unresolved = None;
        Ok(session)
    }

    /// Connected to the audio server, nothing more.
    fn connect(
        voice: VoiceConfig,
        preferred: Option<String>,
        levels: Arc<VoiceLevels>,
    ) -> Result<Self, String> {
        let mainloop = Mainloop::new().ok_or("could not create a PulseAudio main loop")?;
        let props = client_proplist()?;
        let context = Context::new_with_proplist(&mainloop, APP_NAME, &props)
            .ok_or("could not create a PulseAudio context")?;

        let mut session = MicSession {
            capture: None,
            feed: None,
            monitor: None,
            context,
            mainloop,
            changed: Rc::new(Cell::new(false)),
            is_pipewire: false,
            sink_module: None,
            source_module: None,
            input: String::new(),
            preferred,
            original_default: None,
            restore_to: None,
            devices: Vec::new(),
            reasserts: Vec::new(),
            input_retry_at: None,
            no_input_until: None,
            capture_error: None,
            stale_default: None,
            restore_error: None,
            voice,
            processor: VoiceProcessor::new(voice.mode, voice.auto_gain),
            levels,
            skip_bytes: 0,
            next_queue_check: Instant::now() + QUEUE_SETTLE_TIME,
            queue_requested: false,
            queue_answered: Rc::new(Cell::new(false)),
            queue_strikes: 0,
            queue_last_ms: 0,
            samples_in: Vec::new(),
            samples_out: Vec::new(),
            bytes_out: Vec::new(),
        };

        session
            .context
            .connect(None, ContextFlags::NOAUTOSPAWN, None)
            .map_err(|e| format!("could not reach the audio server ({e})"))?;
        session.wait_until("the audio server", CONNECT_TIMEOUT, |s| {
            match s.context.get_state() {
                ContextState::Ready => Some(Ok(())),
                ContextState::Failed | ContextState::Terminated => Some(Err(format!(
                    "no PulseAudio or PipeWire server is running ({})",
                    s.context.errno()
                ))),
                _ => None,
            }
        })?;
        Ok(session)
    }

    fn set_up(&mut self) -> Result<(), String> {
        let server = self.server_info()?;
        self.is_pipewire = server.is_pipewire;
        self.remove_leftovers()?;

        let server = self.server_info()?;
        let sources = self.sources()?;
        // Given back as it was, whatever it is (even a monitor); only a real
        // microphone is a candidate for recording.
        self.restore_to = server
            .default_source
            .clone()
            .filter(|n| n != MIC_SOURCE && !legacy::is_device(n))
            .filter(|n| sources.iter().any(|s| &s.name == n));
        let previous_default = server.default_source.clone();
        self.original_default = server
            .default_source
            .filter(|n| sources.iter().any(|s| &s.name == n && is_mic_candidate(s)));
        self.input = choose_input(
            &sources,
            self.preferred.as_deref(),
            None,
            self.original_default.as_deref(),
        )
        .ok_or("no microphone was found")?;

        // float32 mono at RNNoise's rate, so nothing is converted twice.
        self.sink_module = Some(self.load_module(
            "module-null-sink",
            &format!(
                "sink_name={MIC_SINK} sink_properties='device.description=\"{MIC_SINK_DESCRIPTION}\"' \
                 format=float32le rate={VOICE_RATE} channels=1 channel_map=mono"
            ),
        )?);
        self.source_module = Some(self.load_module(
            "module-remap-source",
            &format!(
                "master={MIC_SINK}.monitor source_name={MIC_SOURCE} \
                 source_properties='device.description=\"{MIC_SOURCE_DESCRIPTION}\" device.icon_name=audio-input-microphone' \
                 channels=1 channel_map=mono"
            ),
        )?);

        self.feed = Some(self.connect_feed()?);
        let input = self.input.clone();
        self.capture = Some(self.connect_capture(&input)?);
        if self.voice.monitor {
            self.monitor = self.connect_monitor().ok();
        }

        // With the pipeline running, make it the microphone apps use.
        self.set_default_source(MIC_SOURCE)?;
        self.stale_default = Some((Instant::now() + DEFAULT_SETTLE, previous_default));
        self.subscribe();
        self.devices = mic_devices(&self.sources()?);
        Ok(())
    }

    // ── Main loop plumbing (as in pulse.rs) ──

    fn iterate(&mut self, timeout: Duration) -> Result<(), String> {
        self.mainloop
            .prepare(Some(MicroSeconds(timeout.as_micros() as u64)))
            .and_then(|_| self.mainloop.poll())
            .and_then(|_| self.mainloop.dispatch())
            .map_err(|e| format!("audio server main loop failed ({e})"))?;
        self.pump();
        match self.context.get_state() {
            ContextState::Failed | ContextState::Terminated => {
                Err("lost the connection to the audio server".into())
            }
            _ => Ok(()),
        }
    }

    fn wait_until<T>(
        &mut self,
        what: &str,
        timeout: Duration,
        mut check: impl FnMut(&mut Self) -> Option<Result<T, String>>,
    ) -> Result<T, String> {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(result) = check(self) {
                return result;
            }
            if Instant::now() >= deadline {
                return Err(format!("timed out waiting for {what}"));
            }
            self.iterate(Duration::from_millis(10))?;
        }
    }

    fn wait_for<T>(&mut self, what: &str, slot: &Rc<RefCell<Option<T>>>) -> Result<T, String> {
        self.wait_until(what, REQUEST_TIMEOUT, |_| slot.borrow_mut().take().map(Ok))
    }

    fn ensure_ready(&self) -> Result<(), String> {
        if self.context.get_state() == ContextState::Ready {
            Ok(())
        } else {
            Err("not connected to the audio server".into())
        }
    }

    // ── Requests ──

    fn server_info(&mut self) -> Result<ServerSnapshot, String> {
        self.ensure_ready()?;
        let slot = Rc::new(RefCell::new(None));
        let fill = Rc::clone(&slot);
        let _op = self.context.introspect().get_server_info(move |info| {
            *fill.borrow_mut() = Some(ServerSnapshot {
                default_source: info.default_source_name.as_ref().map(|s| s.to_string()),
                is_pipewire: info
                    .server_name
                    .as_deref()
                    .unwrap_or_default()
                    .to_ascii_lowercase()
                    .contains("pipewire"),
            });
        });
        self.wait_for("server information", &slot)
    }

    fn sources(&mut self) -> Result<Vec<SourceEntry>, String> {
        self.ensure_ready()?;
        let list = Rc::new(RefCell::new(Vec::new()));
        let slot = Rc::new(RefCell::new(None));
        let (items, done) = (Rc::clone(&list), Rc::clone(&slot));
        let _op = self
            .context
            .introspect()
            .get_source_info_list(move |result| match result {
                ListResult::Item(info) => {
                    let Some(name) = info.name.as_ref().map(|n| n.to_string()) else {
                        return;
                    };
                    items.borrow_mut().push(SourceEntry {
                        description: info
                            .description
                            .as_ref()
                            .map(|d| d.to_string())
                            .unwrap_or_else(|| name.clone()),
                        name,
                        owner_module: info.owner_module,
                        monitor_of: info.monitor_of_sink,
                        priority: info
                            .proplist
                            .get_str("priority.session")
                            .and_then(|p| p.parse().ok())
                            .unwrap_or(0),
                    });
                }
                ListResult::End => *done.borrow_mut() = Some(Ok(())),
                ListResult::Error => *done.borrow_mut() = Some(Err(())),
            });
        self.wait_for("the list of microphones", &slot)?
            .map_err(|_| "the audio server refused to list microphones".to_string())?;
        let sources = list.borrow().clone();
        Ok(sources)
    }

    /// Owner modules of the sinks with this name.
    fn sink_owner(&mut self, name: &str) -> Result<Option<u32>, String> {
        self.ensure_ready()?;
        let found = Rc::new(RefCell::new(None));
        let slot = Rc::new(RefCell::new(None));
        let (hit, done) = (Rc::clone(&found), Rc::clone(&slot));
        let want = name.to_string();
        let _op = self
            .context
            .introspect()
            .get_sink_info_list(move |result| match result {
                ListResult::Item(info) if info.name.as_deref() == Some(want.as_str()) => {
                    *hit.borrow_mut() = Some(info.owner_module);
                }
                ListResult::Item(_) => {}
                ListResult::End => *done.borrow_mut() = Some(true),
                ListResult::Error => *done.borrow_mut() = Some(false),
            });
        if !self.wait_for("the list of output devices", &slot)? {
            return Err("could not list the output devices".into());
        }
        let owner = *found.borrow();
        Ok(owner.flatten())
    }

    fn load_module(&mut self, name: &str, args: &str) -> Result<u32, String> {
        self.ensure_ready()?;
        let slot = Rc::new(RefCell::new(None));
        let fill = Rc::clone(&slot);
        let _op = self
            .context
            .introspect()
            .load_module(name, args, move |index| *fill.borrow_mut() = Some(index));
        let index = self.wait_for("the Tonelynx Microphone to be created", &slot)?;
        if index == u32::MAX {
            let denied = is_access_denied(self.context.errno());
            return Err(match (denied, in_snap()) {
                (true, true) => SNAP_PULSEAUDIO_DENIED.into(),
                (true, false) => {
                    "the audio server denied permission to create the Tonelynx Microphone".into()
                }
                _ => format!("the audio server refused to create the Tonelynx Microphone ({name})"),
            });
        }
        Ok(index)
    }

    fn unload_module(&mut self, index: u32) -> Result<(), String> {
        self.ensure_ready()?;
        let slot = Rc::new(RefCell::new(None));
        let fill = Rc::clone(&slot);
        let _op = self
            .context
            .introspect()
            .unload_module(index, move |ok| *fill.borrow_mut() = Some(ok));
        match self.wait_for("a module to unload", &slot)? {
            true => Ok(()),
            false => Err(format!("could not unload module #{index}")),
        }
    }

    fn set_default_source(&mut self, name: &str) -> Result<(), String> {
        self.ensure_ready()?;
        let slot = Rc::new(RefCell::new(None));
        let fill = Rc::clone(&slot);
        let _op = self
            .context
            .set_default_source(name, move |ok| *fill.borrow_mut() = Some(ok));
        if self.wait_for("the default microphone to change", &slot)? {
            Ok(())
        } else {
            Err(format!(
                "the audio server would not make {name} the default microphone"
            ))
        }
    }

    /// A previous run that crashed leaves its modules behind; Tonelynx is
    /// single-instance (instance.rs), so any found now are stale. So are the
    /// old app's: it has been asked to quit (legacy.rs), and a copy that still
    /// runs sets its microphone up again.
    fn remove_leftovers(&mut self) -> Result<(), String> {
        let mut stale = Vec::new();
        for (source, sink) in [
            (MIC_SOURCE, MIC_SINK),
            (legacy::MIC_SOURCE, legacy::MIC_SINK),
        ] {
            if let Some(source) = self.sources()?.into_iter().find(|s| s.name == source) {
                stale.extend(source.owner_module);
            }
            stale.extend(self.sink_owner(sink)?);
        }
        for index in stale {
            log::info!("Removing leftover Tonelynx Microphone module #{index}");
            self.unload_module(index)?;
        }
        Ok(())
    }

    /// Give the system its microphone back. Every step is tried even when
    /// one fails; `Err` names the ones that did.
    fn close(&mut self) -> Result<(), String> {
        for stream in [self.capture.take(), self.feed.take(), self.monitor.take()]
            .into_iter()
            .flatten()
        {
            let mut stream = stream;
            let _ = stream.disconnect();
        }
        let mut problems = Vec::new();
        let ours = self.source_module.is_some() || self.sink_module.is_some();
        if ours && self.context.get_state() == ContextState::Ready {
            match self.server_info() {
                Ok(s) if s.default_source.as_deref() == Some(MIC_SOURCE) => {
                    if let Err(e) = self.restore_default() {
                        self.restore_error = Some(e.clone());
                        problems.push(e);
                    }
                }
                // Someone else's choice: leave it.
                Ok(_) => {}
                // Unknown, so not changed; removing the Tonelynx Microphone
                // below makes the server pick another if it was the default.
                Err(e) => {
                    let e = format!("could not read the default microphone ({e})");
                    self.restore_error = Some(e.clone());
                    problems.push(e);
                }
            }
            for module in [self.source_module.take(), self.sink_module.take()]
                .into_iter()
                .flatten()
            {
                if let Err(e) = self.unload_module(module) {
                    problems.push(e);
                }
            }
            let _ = self.iterate(Duration::from_millis(10));
        } else if ours {
            problems.push("the audio server connection was lost before the Tonelynx Microphone could be removed".into());
        }
        self.context.disconnect();
        for problem in &problems {
            log::warn!("Switching the microphone off: {problem}");
        }
        if problems.is_empty() {
            Ok(())
        } else {
            Err(problems.join("; "))
        }
    }

    /// Make the microphone from before Tonelynx the default again. Only if
    /// there was none is the one being recorded used instead: one picked only
    /// in Tonelynx must not become the system's choice because the old
    /// default was unplugged meanwhile. Then the server picks one itself once
    /// the Tonelynx Microphone is removed.
    fn restore_default(&mut self) -> Result<(), String> {
        match self.restore_to.clone() {
            Some(target) => {
                // Unplugged meanwhile: the server picks, as when there was none.
                if !self.sources()?.iter().any(|s| s.name == target) {
                    return Ok(());
                }
                self.set_default_source(&target)
            }
            None if !self.input.is_empty() => {
                let input = self.input.clone();
                self.set_default_source(&input)
            }
            None => Ok(()),
        }
    }

    // ── Streams ──

    fn new_stream(&mut self, name: &str) -> Result<Stream, String> {
        let mut props = Proplist::new().ok_or("could not create a property list")?;
        let _ = props.set_str("media.name", name);
        let _ = props.set_str("application.name", APP_NAME);
        if self.is_pipewire {
            // One graph for capture and feed, so the two never drift apart.
            let _ = props.set_str("node.group", "tonelynx-mic");
        }
        Stream::new_with_proplist(&mut self.context, name, &mono_spec(), None, &mut props)
            .ok_or_else(|| format!("could not create the {name} stream"))
    }

    fn connect_feed(&mut self) -> Result<Stream, String> {
        self.ensure_ready()?;
        let mut stream = self.new_stream("Tonelynx Microphone feed")?;
        let attr = BufferAttr {
            maxlength: u32::MAX,
            tlength: bytes_for_ms(FEED_TARGET_MS),
            prebuf: u32::MAX,
            minreq: u32::MAX,
            fragsize: u32::MAX,
        };
        stream
            .connect_playback(
                Some(MIC_SINK),
                Some(&attr),
                StreamFlags::ADJUST_LATENCY
                    | StreamFlags::DONT_MOVE
                    | StreamFlags::AUTO_TIMING_UPDATE,
                None,
                None,
            )
            .map_err(|e| format!("could not play into {MIC_SINK} ({e})"))?;
        self.wait_ready(stream, MIC_SINK)
    }

    fn connect_capture(&mut self, source: &str) -> Result<Stream, String> {
        // Recording our own output would be a loop.
        if source == MIC_SOURCE || source.starts_with(MIC_SINK) {
            return Err("refusing to record the Tonelynx Microphone itself".into());
        }
        self.ensure_ready()?;
        let mut stream = self.new_stream("Tonelynx Microphone capture")?;
        let attr = BufferAttr {
            maxlength: u32::MAX,
            tlength: u32::MAX,
            prebuf: u32::MAX,
            minreq: u32::MAX,
            fragsize: bytes_for_ms(CAPTURE_FRAGMENT_MS),
        };
        stream
            .connect_record(
                Some(source),
                Some(&attr),
                StreamFlags::ADJUST_LATENCY | StreamFlags::DONT_MOVE,
            )
            .map_err(|e| format!("could not record {source} ({e})"))?;
        self.wait_ready(stream, source)
    }

    /// "Hear yourself": the processed voice on the default output, which
    /// follows the user's output like any app.
    fn connect_monitor(&mut self) -> Result<Stream, String> {
        self.ensure_ready()?;
        let mut stream = self.new_stream("Tonelynx Microphone (hear yourself)")?;
        let attr = BufferAttr {
            maxlength: u32::MAX,
            tlength: bytes_for_ms(40),
            prebuf: u32::MAX,
            minreq: u32::MAX,
            fragsize: u32::MAX,
        };
        stream
            .connect_playback(None, Some(&attr), StreamFlags::ADJUST_LATENCY, None, None)
            .map_err(|e| format!("could not play the microphone back ({e})"))?;
        self.wait_ready(stream, "the output")
    }

    fn wait_ready(&mut self, stream: Stream, device: &str) -> Result<Stream, String> {
        self.wait_until(
            &format!("the stream on {device}"),
            REQUEST_TIMEOUT,
            |_| match stream.get_state() {
                StreamState::Ready => Some(Ok(())),
                StreamState::Failed | StreamState::Terminated => Some(Err(format!(
                    "the audio server closed the stream on {device}"
                ))),
                _ => None,
            },
        )?;
        Ok(stream)
    }

    /// Move everything recorded so far through the processor into the feed.
    fn pump(&mut self) {
        let MicSession {
            capture,
            feed,
            monitor,
            processor,
            levels,
            samples_in,
            samples_out,
            bytes_out,
            skip_bytes,
            next_queue_check,
            queue_requested,
            queue_answered,
            queue_strikes,
            queue_last_ms,
            ..
        } = self;
        let Some(capture) = capture
            .as_mut()
            .filter(|c| c.get_state() == StreamState::Ready)
        else {
            return;
        };
        let Some(feed) = feed
            .as_mut()
            .filter(|f| f.get_state() == StreamState::Ready)
        else {
            while let Ok(PeekResult::Data(_) | PeekResult::Hole(_)) = capture.peek() {
                let _ = capture.discard();
            }
            return;
        };
        let mut monitor = monitor
            .as_mut()
            .filter(|m| m.get_state() == StreamState::Ready);

        loop {
            match capture.peek() {
                Ok(PeekResult::Data(data)) => {
                    samples_in.clear();
                    samples_in.extend(
                        data.chunks_exact(4)
                            .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])),
                    );
                }
                Ok(PeekResult::Hole(_)) => {
                    let _ = capture.discard();
                    continue;
                }
                Ok(PeekResult::Empty) => break,
                Err(e) => {
                    log::warn!("Reading the microphone failed: {e}");
                    break;
                }
            }
            let _ = capture.discard();

            processor.process(samples_in, samples_out, Some(levels));
            bytes_out.clear();
            bytes_out.extend(samples_out.iter().flat_map(|s| s.to_le_bytes()));

            if let Some(monitor) = monitor.as_mut() {
                let _ = monitor.write_copy(bytes_out, 0, SeekMode::Relative);
            }
            let mut chunk = &bytes_out[..];
            if *skip_bytes > 0 {
                let skip = (*skip_bytes).min(chunk.len()) / 4 * 4;
                *skip_bytes -= skip.min(*skip_bytes);
                chunk = &chunk[skip..];
            }
            if !chunk.is_empty() {
                if let Err(e) = feed.write_copy(chunk, 0, SeekMode::Relative) {
                    log::warn!("Writing the processed voice failed: {e}");
                    break;
                }
            }
        }

        // Keep the feed's own queue short (see pulse.rs for why this
        // measures Tonelynx's queue and not the total latency).
        if queue_answered.replace(false) {
            *queue_requested = false;
            if let Some(t) = feed.get_timing_info() {
                if t.write_index_corrupt == 0 && t.read_index_corrupt == 0 {
                    let queued = (t.write_index - t.read_index).max(0) as u64;
                    let queued_ms = queued * 1000 / u64::from(bytes_for_ms(1000));
                    let draining = queued_ms + 10 < *queue_last_ms;
                    *queue_last_ms = queued_ms;
                    if queued_ms > QUEUE_LIMIT_MS && !draining {
                        *queue_strikes += 1;
                    } else {
                        *queue_strikes = 0;
                    }
                    if *queue_strikes >= QUEUE_STRIKES {
                        *queue_strikes = 0;
                        let excess_ms = queued_ms - u64::from(FEED_TARGET_MS);
                        *skip_bytes = bytes_for_ms(excess_ms as u32) as usize;
                        log::info!(
                            "Microphone queue at {queued_ms} ms; skipping ahead {excess_ms} ms"
                        );
                    }
                }
            }
        }
        if !*queue_requested && Instant::now() >= *next_queue_check {
            *next_queue_check = Instant::now() + QUEUE_CHECK_INTERVAL;
            *queue_requested = true;
            let answered = Rc::clone(queue_answered);
            let _op = feed.update_timing_info(Some(Box::new(move |_| answered.set(true))));
        }
    }

    // ── Reacting to changes ──

    fn subscribe(&mut self) {
        let changed = Rc::clone(&self.changed);
        self.context
            .set_subscribe_callback(Some(Box::new(move |facility, _, _| {
                if matches!(
                    facility,
                    Some(Facility::Source) | Some(Facility::Server) | Some(Facility::Module)
                ) {
                    changed.set(true);
                }
            })));
        let _op = self.context.subscribe(
            InterestMaskSet::SOURCE | InterestMaskSet::SERVER | InterestMaskSet::MODULE,
            |_| {},
        );
    }

    fn run(&mut self, rx: &Receiver<Command>, publisher: &Publisher) -> End {
        loop {
            if let Err(e) = self.iterate(POLL_INTERVAL) {
                return End::Lost(e);
            }
            loop {
                match rx.try_recv() {
                    Ok(Command::Shutdown) => return End::Shutdown,
                    Ok(Command::Voice(voice)) => self.apply_voice(voice),
                    Ok(Command::SetInput(source)) => {
                        log::info!(
                            "Microphone requested: {}",
                            source.as_deref().unwrap_or("automatic")
                        );
                        self.preferred = source;
                        if let Err(e) = self.reconcile() {
                            return End::Lost(e);
                        }
                        publisher.update(|s| self.describe(s));
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return End::Shutdown,
                }
            }

            if !self
                .feed
                .as_ref()
                .is_some_and(|s| s.get_state() == StreamState::Ready)
            {
                return End::Lost("the Tonelynx Microphone was removed".into());
            }
            let capture_alive = self
                .capture
                .as_ref()
                .is_some_and(|s| s.get_state() == StreamState::Ready);
            let now = Instant::now();
            let retry_due = self.input_retry_at.is_none_or(|at| now >= at)
                && self.no_input_until.is_none_or(|at| now >= at);
            if self
                .stale_default
                .as_ref()
                .is_some_and(|(at, _)| now >= *at)
            {
                // Still not reported: look once more, now taking it at its word.
                self.stale_default = None;
                self.changed.set(true);
            }
            // A switch that failed is tried again when its backoff ends, also
            // while the previous microphone still records.
            let switch_due = self.input_retry_at.is_some_and(|at| now >= at);
            if self.changed.replace(false) || switch_due || (!capture_alive && retry_due) {
                if let Err(e) = self.reconcile() {
                    return End::Lost(e);
                }
                publisher.update(|s| self.describe(s));
            }
        }
    }

    fn apply_voice(&mut self, voice: VoiceConfig) {
        self.processor.set_mode(voice.mode);
        self.processor.set_auto_gain(voice.auto_gain);
        match (voice.monitor, self.monitor.is_some()) {
            (true, false) => match self.connect_monitor() {
                Ok(stream) => self.monitor = Some(stream),
                Err(e) => log::warn!("Hear yourself unavailable: {e}"),
            },
            (false, true) => {
                if let Some(mut stream) = self.monitor.take() {
                    let _ = stream.disconnect();
                }
            }
            _ => {}
        }
        self.voice = voice;
    }

    fn reconcile(&mut self) -> Result<(), String> {
        let server = self.server_info()?;
        let sources = self.sources()?;
        if !sources.iter().any(|s| s.name == MIC_SOURCE) {
            return Err("the Tonelynx Microphone was removed".into());
        }

        match server.default_source.as_deref() {
            Some(MIC_SOURCE) => self.stale_default = None,
            // The server hasn't caught up with Tonelynx's own change yet: the
            // default from before is not a new choice (any other one is).
            Some(d)
                if self
                    .stale_default
                    .as_ref()
                    .is_some_and(|(_, old)| old.as_deref() == Some(d)) => {}
            Some(other)
                if sources
                    .iter()
                    .any(|s| s.name == other && is_mic_candidate(s)) =>
            {
                // The user picked a real microphone in the system settings,
                // or a headset just connected: process that one instead.
                log::info!("System microphone changed to {other}; following it");
                self.preferred = Some(other.to_string());
                self.restore_to = Some(other.to_string());
                self.reassert_default(Some(other.to_string()));
            }
            other => {
                let other = other.map(str::to_string);
                self.reassert_default(other);
            }
        }

        let current_ok = self
            .capture
            .as_ref()
            .is_some_and(|s| s.get_state() == StreamState::Ready);
        let want = choose_input(
            &sources,
            self.preferred.as_deref(),
            current_ok.then_some(self.input.as_str()),
            self.original_default.as_deref(),
        );
        match want {
            Some(want) if want != self.input || !current_ok => self.switch_input(&want),
            // Nothing to switch to: no retry pending.
            Some(_) => self.input_retry_at = None,
            None => self.lose_input(),
        }
        self.devices = mic_devices(&sources);
        Ok(())
    }

    /// The last microphone is gone. Say so (see `describe`), and look again
    /// every `NO_INPUT_RETRY`, or as soon as the server reports a new one.
    /// The Tonelynx Microphone stays, silent, so calls keep their input.
    fn lose_input(&mut self) {
        if let Some(mut old) = self.capture.take() {
            let _ = old.disconnect();
        }
        if !self.input.is_empty() {
            log::warn!("No microphone left to record");
            self.input.clear();
            self.levels.reset();
        }
        self.capture_error = None;
        self.no_input_until = Some(Instant::now() + NO_INPUT_RETRY);
    }

    /// `observed`: the default the server reports now, which it may keep
    /// reporting for a moment after the change.
    fn reassert_default(&mut self, observed: Option<String>) {
        let now = Instant::now();
        self.reasserts
            .retain(|t| now.duration_since(*t) < REASSERT_WINDOW);
        if self.reasserts.len() >= MAX_REASSERTS {
            log::warn!("Another program keeps changing the default microphone; leaving it alone");
            return;
        }
        self.reasserts.push(now);
        match self.set_default_source(MIC_SOURCE) {
            Ok(()) => self.stale_default = Some((Instant::now() + DEFAULT_SETTLE, observed)),
            Err(e) => log::warn!("Could not make the Tonelynx Microphone the default again: {e}"),
        }
    }

    fn switch_input(&mut self, source: &str) {
        if self.input_retry_at.is_some_and(|at| Instant::now() < at) {
            return;
        }
        match self.connect_capture(source) {
            Ok(stream) => {
                if let Some(mut old) = self.capture.replace(stream) {
                    let _ = old.disconnect();
                }
                log::info!("Recording the microphone {source}");
                self.input = source.to_string();
                self.input_retry_at = None;
                self.no_input_until = None;
                self.capture_error = None;
            }
            Err(e) => {
                self.input_retry_at = Some(Instant::now() + Duration::from_secs(1));
                let old_alive = self
                    .capture
                    .as_ref()
                    .is_some_and(|c| c.get_state() == StreamState::Ready);
                if old_alive {
                    log::error!("Keeping the previous microphone: {e}");
                } else {
                    // Nothing is being recorded: say so while retrying.
                    log::error!("Cannot record a microphone: {e}");
                    if let Some(mut dead) = self.capture.take() {
                        let _ = dead.disconnect();
                    }
                    self.levels.reset();
                    self.capture_error = Some(e);
                }
            }
        }
    }

    fn describe(&self, status: &mut MicStatus) {
        status.devices = self.devices.clone();
        status.preferred = self.preferred.clone();
        if let Some(reason) = &self.capture_error {
            status.state = MicState::Error;
            status.message = Some(user_message(reason).to_string());
            status.hint = user_hint(reason).map(str::to_string);
            status.input = None;
        } else if self.input.is_empty() {
            status.state = MicState::Error;
            status.message = Some(user_message("no microphone was found").to_string());
            status.hint = None;
            status.input = None;
        } else {
            status.state = MicState::Running;
            status.message = None;
            status.hint = None;
            status.input = Some(self.input.clone());
        }
    }
}

/// A real microphone: not a monitor of an output, not Tonelynx's own (nor the
/// old app's).
fn is_mic_candidate(source: &SourceEntry) -> bool {
    source.monitor_of.is_none()
        && source.name != MIC_SOURCE
        && !source.name.ends_with(".monitor")
        && !legacy::is_device(&source.name)
}

fn mic_devices(sources: &[SourceEntry]) -> Vec<AudioSource> {
    sources
        .iter()
        .filter(|s| is_mic_candidate(s))
        .map(|s| AudioSource {
            name: s.name.clone(),
            description: s.description.clone(),
        })
        .collect()
}

/// The user's choice if it is plugged in, else the current one, else the
/// default from before Tonelynx, else the highest-priority microphone.
fn choose_input(
    sources: &[SourceEntry],
    preferred: Option<&str>,
    current: Option<&str>,
    original: Option<&str>,
) -> Option<String> {
    let usable = |name: &&str| {
        sources
            .iter()
            .any(|s| s.name == *name && is_mic_candidate(s))
    };
    preferred
        .filter(usable)
        .or_else(|| current.filter(usable))
        .or_else(|| original.filter(usable))
        .map(str::to_string)
        .or_else(|| {
            sources
                .iter()
                .filter(|s| is_mic_candidate(s))
                .max_by_key(|s| s.priority)
                .map(|s| s.name.clone())
        })
}

const SNAP_PULSEAUDIO_DENIED: &str = "PulseAudio's snap policy does not let snaps create audio \
     devices, so the snap cannot add the Tonelynx Microphone";

fn user_message(reason: &str) -> &'static str {
    let reason = reason.to_ascii_lowercase();
    if reason.contains("snap policy") {
        "PulseAudio doesn't allow this in a snap"
    } else if reason.contains("no microphone") {
        "No microphone found"
    } else if reason.contains("could not record") || reason.contains("closed the stream") {
        "Can't record the microphone"
    } else if reason.contains("audio server") || reason.contains("pulseaudio") {
        "Waiting for the audio server…"
    } else {
        "Microphone setup failed — retrying"
    }
}

fn user_hint(reason: &str) -> Option<&'static str> {
    let reason = reason.to_ascii_lowercase();
    if reason.contains("snap policy") {
        Some(
            "Your system runs PulseAudio, which doesn't let snaps add audio devices. Install the \
             .deb, .rpm or AppImage from tonelynx.pages.dev to use the Tonelynx Microphone.",
        )
    } else if in_snap()
        && (reason.contains("could not record") || reason.contains("closed the stream"))
    {
        Some("Allow the snap to record, then try again: sudo snap connect tonelynx:audio-record")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(name: &str, monitor: bool, priority: i64) -> SourceEntry {
        SourceEntry {
            name: name.into(),
            description: name.into(),
            owner_module: None,
            monitor_of: monitor.then_some(0),
            priority,
        }
    }

    #[test]
    fn never_records_itself_or_a_monitor() {
        let sources = vec![
            source(MIC_SOURCE, false, 9000),
            source("tonelynx_sink.monitor", true, 8000),
            source("alsa_output.pci.monitor", true, 7000),
            source("alsa_input.usb-headset", false, 100),
        ];
        assert_eq!(
            choose_input(&sources, None, None, None).as_deref(),
            Some("alsa_input.usb-headset")
        );
        assert_eq!(
            choose_input(
                &sources,
                Some(MIC_SOURCE),
                Some("tonelynx_sink.monitor"),
                None
            )
            .as_deref(),
            Some("alsa_input.usb-headset")
        );
        let listed: Vec<String> = mic_devices(&sources).into_iter().map(|d| d.name).collect();
        assert_eq!(listed, ["alsa_input.usb-headset"]);
    }

    #[test]
    fn input_choice_order() {
        let sources = vec![
            source("builtin", false, 1000),
            source("usb", false, 2000),
            source("webcam", false, 500),
        ];
        assert_eq!(
            choose_input(&sources, Some("webcam"), Some("builtin"), Some("usb")).as_deref(),
            Some("webcam")
        );
        assert_eq!(
            choose_input(&sources, Some("gone"), Some("builtin"), Some("usb")).as_deref(),
            Some("builtin")
        );
        assert_eq!(
            choose_input(&sources, None, None, Some("usb")).as_deref(),
            Some("usb")
        );
        assert_eq!(
            choose_input(&sources, None, None, None).as_deref(),
            Some("usb")
        );
        assert_eq!(choose_input(&[], None, None, None), None);
    }

    #[test]
    fn errors_read_plainly() {
        assert_eq!(
            user_message("no microphone was found"),
            "No microphone found"
        );
        assert_eq!(
            user_message("could not record alsa_input.x (Access denied)"),
            "Can't record the microphone"
        );
        assert_eq!(
            user_message(SNAP_PULSEAUDIO_DENIED),
            "PulseAudio doesn't allow this in a snap"
        );
        assert!(user_hint(SNAP_PULSEAUDIO_DENIED).is_some());
    }
}
