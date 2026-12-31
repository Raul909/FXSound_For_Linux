//! What Tonelynx does to your voice before calls and recordings hear it.
//!
//! ```text
//!   microphone ─▶ rumble filter ─▶ RNNoise ─▶ voice gate ─▶ auto volume ─▶ limiter ─▶ "Tonelynx Microphone"
//!                                     └─ the unprocessed voice, delayed to match, mixed back in Light/Off
//! ```
//!
//! Noise suppression is RNNoise, Xiph's recurrent network trained to tell
//! speech from noise, through `nnnoiseless` (a pure-Rust port). It works on
//! 10 ms frames of 48 kHz mono and reports how likely each frame is to hold
//! speech, which drives the voice gate and auto volume.
//!
//! The modes, like the ones voice-chat apps offer:
//! - **Off**: your voice as recorded, minus low rumble.
//! - **Light**: RNNoise with a fifth of the original mixed back in, so steady
//!   noise (fans, hum) drops by about 14 dB and the room still sounds natural.
//! - **Standard**: everything RNNoise removes.
//! - **Voice isolation**: Standard, plus a gate that closes when nobody is
//!   speaking, silencing keyboard clicks and noise between words.
//!
//! RNNoise always runs, also in Off, so its delay never changes: switching
//! modes only moves a crossfade, and never jumps or clicks. Latency is 20 ms:
//! one frame of buffering plus RNNoise's own frame.
//!
//! Nothing here allocates once running, as long as each call's input is no
//! longer than the largest one before it (the buffers keep what they grew
//! to; mic.rs reads 10 ms at a time). Nothing talks to the audio server, so
//! all of it is unit-tested directly.

use nnnoiseless::{DenoiseState, FRAME_SIZE};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU32, Ordering};

/// The rate RNNoise works at; the microphone streams are opened at it.
pub const VOICE_RATE: u32 = 48_000;
const FRAME: usize = FRAME_SIZE; // 480 samples, 10 ms
/// RNNoise's output lags its input by one frame (measured).
const RNNOISE_DELAY: usize = FRAME;
/// RNNoise expects 16-bit sample values in f32.
const I16: f32 = 32768.0;

/// Rumble filter corner: below the lowest voice fundamental.
const HIGH_PASS_HZ: f32 = 80.0;
/// How much unprocessed voice Light mixes back: -14 dB of noise at most.
const LIGHT_DRY: f32 = 0.2;
/// Voice isolation: the gate opens above this speech probability, stays open
/// this long after the last voiced frame, and closes down to this gain.
const GATE_OPEN: f32 = 0.5;
const GATE_HOLD_FRAMES: u32 = 25; // 250 ms: word tails and short pauses
const GATE_FLOOR: f32 = 0.02; // -34 dB
/// Auto volume: speech is brought towards this level, within these limits,
/// and the gain only moves while someone is speaking.
const AGC_TARGET_DB: f32 = -20.0;
const AGC_MIN_DB: f32 = -6.0;
const AGC_MAX_DB: f32 = 18.0;
const AGC_UP_DB_PER_FRAME: f32 = 0.05; // 5 dB/s
const AGC_DOWN_DB_PER_FRAME: f32 = 0.5; // 50 dB/s: a shout is tamed fast
const AGC_SPEECH: f32 = 0.6;
/// Limiter ceiling: -1 dBFS.
const LIMIT: f32 = 0.891;

/// Noise suppression strength.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NoiseMode {
    Off,
    Light,
    #[default]
    Standard,
    Isolation,
}

impl NoiseMode {
    /// Share of the unprocessed (but rumble-filtered) voice in the output.
    fn dry(self) -> f32 {
        match self {
            NoiseMode::Off => 1.0,
            NoiseMode::Light => LIGHT_DRY,
            NoiseMode::Standard | NoiseMode::Isolation => 0.0,
        }
    }
}

/// Levels for the window's meters, written by the audio thread and read by
/// the UI without locking. Values are dBFS peaks with a gentle fall, and the
/// latest speech probability.
#[derive(Debug)]
pub struct VoiceLevels {
    input: AtomicU32,
    output: AtomicU32,
    voice: AtomicU32,
}

impl Default for VoiceLevels {
    fn default() -> Self {
        let silent = (-90.0f32).to_bits();
        Self {
            input: AtomicU32::new(silent),
            output: AtomicU32::new(silent),
            voice: AtomicU32::new(0),
        }
    }
}

impl VoiceLevels {
    /// (input dBFS, output dBFS, speech probability 0–1)
    pub fn read(&self) -> (f32, f32, f32) {
        let get = |a: &AtomicU32| f32::from_bits(a.load(Ordering::Relaxed));
        (get(&self.input), get(&self.output), get(&self.voice))
    }

    fn store(&self, input: f32, output: f32, voice: f32) {
        self.input.store(input.to_bits(), Ordering::Relaxed);
        self.output.store(output.to_bits(), Ordering::Relaxed);
        self.voice.store(voice.to_bits(), Ordering::Relaxed);
    }

    /// Back to silence, e.g. when the microphone stops.
    pub fn reset(&self) {
        self.store(-90.0, -90.0, 0.0);
    }
}

/// Second-order Butterworth high-pass (RBJ), mono.
struct HighPass {
    b: [f32; 3],
    a: [f32; 2],
    x: [f32; 2],
    y: [f32; 2],
}

impl HighPass {
    fn new(freq: f32) -> Self {
        let w0 = 2.0 * std::f32::consts::PI * freq / VOICE_RATE as f32;
        let alpha = w0.sin() / (2.0 * std::f32::consts::FRAC_1_SQRT_2);
        let cos = w0.cos();
        let a0 = 1.0 + alpha;
        Self {
            b: [
                (1.0 + cos) / 2.0 / a0,
                -(1.0 + cos) / a0,
                (1.0 + cos) / 2.0 / a0,
            ],
            a: [-2.0 * cos / a0, (1.0 - alpha) / a0],
            x: [0.0; 2],
            y: [0.0; 2],
        }
    }

    fn process(&mut self, x: f32) -> f32 {
        let y = self.b[0] * x + self.b[1] * self.x[0] + self.b[2] * self.x[1]
            - self.a[0] * self.y[0]
            - self.a[1] * self.y[1];
        self.x = [x, self.x[0]];
        // Flush denormals in long silence.
        self.y = [if y.abs() < 1e-20 { 0.0 } else { y }, self.y[0]];
        y
    }
}

/// Coefficient for a one-pole smoother with time constant `seconds`.
fn smoothing(seconds: f32) -> f32 {
    1.0 - (-1.0 / (seconds * VOICE_RATE as f32)).exp()
}

fn db(x: f32) -> f32 {
    20.0 * x.max(1e-9).log10()
}

fn from_db(d: f32) -> f32 {
    10f32.powf(d / 20.0)
}

pub struct VoiceProcessor {
    denoise: Box<DenoiseState<'static>>,
    mode: NoiseMode,
    auto_gain: bool,

    /// Input waiting for a full frame, and processed output waiting to be
    /// handed out. Their lengths always add up to one frame.
    pending: Vec<f32>,
    ready: VecDeque<f32>,
    frame_in: [f32; FRAME],
    frame_scaled: [f32; FRAME],
    frame_out: [f32; FRAME],
    /// The rumble-filtered input, delayed to line up with RNNoise's output.
    dry_delay: VecDeque<f32>,

    high_pass: HighPass,
    mix: f32,
    mix_coef: f32,
    gate: f32,
    gate_hold: u32,
    gate_attack: f32,
    gate_release: f32,
    agc_db: f32,
    speech_db: f32,
    limiter: f32,
    limiter_release: f32,

    levels_in: f32,
    levels_out: f32,
}

impl VoiceProcessor {
    pub fn new(mode: NoiseMode, auto_gain: bool) -> Self {
        let mut ready = VecDeque::with_capacity(FRAME * 4);
        ready.extend(std::iter::repeat_n(0.0, FRAME));
        let mut dry_delay = VecDeque::with_capacity(RNNOISE_DELAY + FRAME);
        dry_delay.extend(std::iter::repeat_n(0.0, RNNOISE_DELAY));
        Self {
            denoise: DenoiseState::new(),
            mode,
            auto_gain,
            pending: Vec::with_capacity(FRAME * 4),
            ready,
            frame_in: [0.0; FRAME],
            frame_scaled: [0.0; FRAME],
            frame_out: [0.0; FRAME],
            dry_delay,
            high_pass: HighPass::new(HIGH_PASS_HZ),
            mix: mode.dry(),
            mix_coef: smoothing(0.02),
            gate: 1.0,
            gate_hold: 0,
            gate_attack: smoothing(0.003),
            gate_release: smoothing(0.06),
            agc_db: 0.0,
            speech_db: AGC_TARGET_DB,
            limiter: 1.0,
            limiter_release: smoothing(0.05),
            levels_in: -90.0,
            levels_out: -90.0,
        }
    }

    /// Takes effect smoothly over about 20 ms.
    pub fn set_mode(&mut self, mode: NoiseMode) {
        self.mode = mode;
    }

    pub fn set_auto_gain(&mut self, on: bool) {
        self.auto_gain = on;
    }

    /// Delay from input to output, in samples (20 ms).
    #[cfg_attr(not(test), allow(dead_code))]
    pub const LATENCY: usize = FRAME + RNNOISE_DELAY;

    /// Process mono samples at 48 kHz in [-1, 1]. `output` gets exactly as
    /// many samples as `input` holds, `LATENCY` samples later.
    pub fn process(&mut self, input: &[f32], output: &mut Vec<f32>, levels: Option<&VoiceLevels>) {
        self.pending.extend_from_slice(input);
        let mut start = 0;
        let mut voice = None;
        while self.pending.len() - start >= FRAME {
            self.frame_in
                .copy_from_slice(&self.pending[start..start + FRAME]);
            voice = Some(self.process_frame());
            start += FRAME;
        }
        self.pending.drain(..start);

        output.clear();
        for _ in 0..input.len() {
            output.push(self.ready.pop_front().unwrap_or(0.0));
        }

        if let (Some(levels), Some(voice)) = (levels, voice) {
            levels.store(self.levels_in, self.levels_out, voice);
        }
    }

    /// One 10 ms frame from `frame_in` into `ready`. Returns RNNoise's speech
    /// probability for it.
    fn process_frame(&mut self) -> f32 {
        let mut peak_in = 0.0f32;
        for (i, x) in self.frame_in.iter_mut().enumerate() {
            peak_in = peak_in.max(x.abs());
            *x = self.high_pass.process(*x);
            self.frame_scaled[i] = *x * I16;
        }
        let voice = self
            .denoise
            .process_frame(&mut self.frame_out, &self.frame_scaled);

        // Voice isolation: open on speech, hold through short pauses, then
        // close. The gate acts on output one frame behind its input, so it
        // opens a little before each word, never clipping its start.
        let gate_target = if self.mode != NoiseMode::Isolation {
            1.0
        } else if voice >= GATE_OPEN {
            self.gate_hold = GATE_HOLD_FRAMES;
            1.0
        } else if self.gate_hold > 0 {
            self.gate_hold -= 1;
            1.0
        } else {
            GATE_FLOOR
        };

        // Auto volume follows speech only, so pauses never pump up the noise.
        let mut frame_peak = 0.0f32;
        let mut frame_energy = 0.0f32;
        let mix_target = self.mode.dry();
        let agc_from = self.agc_db;
        let mut out = [0.0f32; FRAME];
        for (i, o) in out.iter_mut().enumerate() {
            self.dry_delay.push_back(self.frame_in[i]);
            let dry = self.dry_delay.pop_front().unwrap_or(0.0);
            let wet = self.frame_out[i] / I16;
            self.mix += (mix_target - self.mix) * self.mix_coef;
            let coef = if gate_target > self.gate {
                self.gate_attack
            } else {
                self.gate_release
            };
            self.gate += (gate_target - self.gate) * coef;
            let y = (wet + (dry - wet) * self.mix) * self.gate;
            frame_energy += y * y;
            *o = y;
        }

        let rms_db = db((frame_energy / FRAME as f32).sqrt());
        let agc_target = if self.auto_gain {
            if voice >= AGC_SPEECH && rms_db > -60.0 {
                self.speech_db += (rms_db - self.speech_db) * 0.05;
            }
            (AGC_TARGET_DB - self.speech_db).clamp(AGC_MIN_DB, AGC_MAX_DB)
        } else {
            0.0
        };
        let step = (agc_target - self.agc_db).clamp(-AGC_DOWN_DB_PER_FRAME, AGC_UP_DB_PER_FRAME);
        if voice >= AGC_SPEECH || !self.auto_gain {
            self.agc_db += step;
        }

        // Ramp the gain across the frame, then limit.
        let (g0, g1) = (from_db(agc_from), from_db(self.agc_db));
        for (i, o) in out.iter_mut().enumerate() {
            let g = g0 + (g1 - g0) * (i as f32 / FRAME as f32);
            let mut y = *o * g;
            let needed = if y.abs() > LIMIT {
                LIMIT / y.abs()
            } else {
                1.0
            };
            // Recover towards 1, but never past what this sample allows.
            self.limiter = (self.limiter + (1.0 - self.limiter) * self.limiter_release).min(needed);
            y *= self.limiter;
            frame_peak = frame_peak.max(y.abs());
            self.ready.push_back(y);
        }

        // Meters fall at about 30 dB/s so a word stays visible.
        self.levels_in = db(peak_in).max(self.levels_in - 0.3).max(-90.0);
        self.levels_out = db(frame_peak).max(self.levels_out - 0.3).max(-90.0);
        voice
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: usize = VOICE_RATE as usize;

    /// Deterministic noise, roughly pink (fan-like), at `level` RMS.
    fn noise(len: usize, level: f32, seed: u32) -> Vec<f32> {
        let mut s = seed;
        let mut b = [0.0f32; 3];
        let raw: Vec<f32> = (0..len)
            .map(|_| {
                s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let w = (s >> 8) as f32 / (1u32 << 24) as f32 - 0.5;
                b[0] = 0.997 * b[0] + 0.029 * w;
                b[1] = 0.985 * b[1] + 0.032 * w;
                b[2] = 0.950 * b[2] + 0.048 * w;
                b[0] + b[1] + b[2] + 0.02 * w
            })
            .collect();
        let rms = (raw.iter().map(|x| x * x).sum::<f32>() / len as f32).sqrt();
        raw.iter().map(|x| x / rms * level).collect()
    }

    fn rms_db(x: &[f32]) -> f32 {
        db((x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt())
    }

    /// Run `input` through in uneven chunks, as audio arrives from a server.
    fn run(p: &mut VoiceProcessor, input: &[f32]) -> Vec<f32> {
        let mut out = Vec::new();
        let mut buf = Vec::new();
        let sizes = [441, 128, 960, 7, 480, 1024, 256];
        let (mut i, mut k) = (0, 0);
        while i < input.len() {
            let n = sizes[k % sizes.len()].min(input.len() - i);
            p.process(&input[i..i + n], &mut buf, None);
            out.extend_from_slice(&buf);
            i += n;
            k += 1;
        }
        out
    }

    #[test]
    fn output_matches_input_length_with_constant_latency() {
        let mut p = VoiceProcessor::new(NoiseMode::Off, false);
        // An impulse well after start-up comes out exactly LATENCY later.
        let mut input = vec![0.0f32; SR];
        input[SR / 2] = 0.5;
        let out = run(&mut p, &input);
        assert_eq!(out.len(), input.len());
        let peak = out
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
            .unwrap()
            .0;
        assert!(
            (peak as i64 - (SR / 2 + VoiceProcessor::LATENCY) as i64).abs() <= 2,
            "impulse at {peak}"
        );
    }

    #[test]
    fn off_passes_the_voice_band_untouched() {
        let mut p = VoiceProcessor::new(NoiseMode::Off, false);
        let tone: Vec<f32> = (0..SR * 2)
            .map(|i| 0.1 * (2.0 * std::f32::consts::PI * 1000.0 * i as f32 / SR as f32).sin())
            .collect();
        let out = run(&mut p, &tone);
        let diff = rms_db(&out[SR..]) - rms_db(&tone[SR..]);
        assert!(diff.abs() < 0.1, "{diff} dB");
    }

    #[test]
    fn rumble_is_filtered() {
        let mut p = VoiceProcessor::new(NoiseMode::Off, false);
        let hum: Vec<f32> = (0..SR * 2)
            .map(|i| 0.3 * (2.0 * std::f32::consts::PI * 20.0 * i as f32 / SR as f32).sin())
            .collect();
        let out = run(&mut p, &hum);
        assert!(rms_db(&out[SR..]) - rms_db(&hum[SR..]) < -20.0);
    }

    #[test]
    fn noise_reduction_grows_with_the_mode() {
        // Measured against Off, which only takes out the rumble, so this is
        // what noise suppression itself removes.
        let fan = noise(SR * 4, 0.03, 7);
        let level = |mode| {
            let mut p = VoiceProcessor::new(mode, false);
            let out = run(&mut p, &fan);
            rms_db(&out[SR * 2..])
        };
        let off = level(NoiseMode::Off);
        let light = off - level(NoiseMode::Light);
        let standard = off - level(NoiseMode::Standard);
        let isolation = off - level(NoiseMode::Isolation);
        eprintln!("noise below Off: light {light:.1} dB, standard {standard:.1} dB, isolation {isolation:.1} dB");
        assert!(
            (rms_db(&fan[SR * 2..]) - off).abs() < 6.0,
            "the rumble filter alone took {}",
            rms_db(&fan[SR * 2..]) - off
        );
        assert!((8.0..16.0).contains(&light), "light {light}");
        assert!(standard > 15.0, "standard {standard}");
        assert!(isolation > 30.0, "isolation {isolation}");
        assert!(isolation > standard && standard > light);
    }

    /// What the processing costs: the time it takes, as a share of the audio's
    /// own length (wall-clock, so another busy process inflates it). A
    /// measurement, not a check: `cargo test --release --lib
    /// cost_of_processing -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn cost_of_processing() {
        let input = speech();
        let mut out = Vec::new();
        for mode in [NoiseMode::Off, NoiseMode::Standard, NoiseMode::Isolation] {
            let mut p = VoiceProcessor::new(mode, true);
            let started = std::time::Instant::now();
            let mut audio_secs = 0.0;
            while started.elapsed().as_secs_f64() < 2.0 {
                for chunk in input.chunks(480) {
                    p.process(chunk, &mut out, None);
                }
                audio_secs += input.len() as f64 / f64::from(VOICE_RATE);
            }
            let share = started.elapsed().as_secs_f64() / audio_secs * 100.0;
            println!("{mode:?}: {share:.2}% of real time");
        }
    }

    /// Six seconds of a person reading aloud (see tests/fixtures/README.md).
    fn speech() -> Vec<f32> {
        let wav = include_bytes!("../tests/fixtures/speech-48k.wav");
        let data = wav
            .windows(4)
            .position(|w| w == b"data")
            .expect("a data chunk")
            + 8;
        wav[data..]
            .chunks_exact(2)
            .map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / I16)
            .collect()
    }

    /// Per 10 ms frame of the clean speech: is someone talking?
    fn talking(clean: &[f32]) -> Vec<bool> {
        clean.chunks(FRAME).map(|f| rms_db(f) > -38.0).collect()
    }

    struct Measured {
        /// How much quieter the pauses got, in dB, against Off.
        pause_reduction: f32,
        /// Voice level change while talking, in dB, against Off.
        voice_change: f32,
        /// How closely the voice follows the clean voice through Off (1 = the
        /// same waveform). A sample-by-sample error measure would count
        /// RNNoise's gentle reshaping of the voice as noise, so similarity is
        /// what is checked.
        voice_similarity: f32,
    }

    /// A call: noise throughout, two stretches of speech with pauses around
    /// them. Everything is compared with Off on the same input (rumble filter
    /// and delay only), so what is measured is the noise suppression.
    fn measure(mode: NoiseMode) -> Measured {
        let voice = speech();
        let mut clean = vec![0.0f32; SR * 3 / 2];
        clean.extend_from_slice(&voice[..SR * 3]);
        clean.extend(std::iter::repeat_n(0.0, SR * 3 / 2));
        clean.extend_from_slice(&voice[SR * 3..SR * 6]);
        clean.extend(std::iter::repeat_n(0.0, SR * 3 / 2));
        let fan = noise(clean.len(), 0.012, 11); // -38 dBFS, about 13 dB below the voice
        let input: Vec<f32> = clean.iter().zip(&fan).map(|(s, n)| s + n).collect();

        let reference = run(&mut VoiceProcessor::new(NoiseMode::Off, false), &clean);
        let noisy = run(&mut VoiceProcessor::new(NoiseMode::Off, false), &input);
        let out = run(&mut VoiceProcessor::new(mode, false), &input);

        // Where to look, in output time: speech stretches, and pauses from
        // half a second after speech ends (the gate's hold and release).
        let lat = VoiceProcessor::LATENCY;
        let speech_at = [SR * 3 / 2..SR * 9 / 2, SR * 6..SR * 9];
        let pauses_at = [SR..SR * 3 / 2, SR * 5..SR * 6, SR * 19 / 2..SR * 10];
        let take = |x: &[f32], ranges: &[std::ops::Range<usize>]| -> Vec<f32> {
            ranges
                .iter()
                .flat_map(|r| x[r.start + lat..r.end + lat].iter().copied())
                .collect()
        };
        let (r, o) = (take(&reference, &speech_at), take(&out, &speech_at));
        let dot = |a: &[f32], b: &[f32]| {
            a.iter()
                .zip(b)
                .map(|(&x, &y)| x as f64 * y as f64)
                .sum::<f64>()
        };
        Measured {
            pause_reduction: rms_db(&take(&noisy, &pauses_at)) - rms_db(&take(&out, &pauses_at)),
            voice_change: rms_db(&o) - rms_db(&r),
            voice_similarity: (dot(&o, &r) / (dot(&o, &o) * dot(&r, &r)).sqrt()) as f32,
        }
    }

    #[test]
    fn speech_survives_and_noise_goes() {
        let [light, standard, isolation] =
            [NoiseMode::Light, NoiseMode::Standard, NoiseMode::Isolation].map(|mode| {
                let m = measure(mode);
                eprintln!(
                    "{mode:?}: pauses {:.1} dB quieter, voice {:+.1} dB, similarity {:.3}",
                    m.pause_reduction, m.voice_change, m.voice_similarity
                );
                // The voice keeps its level in every mode.
                assert!(
                    m.voice_change.abs() < 1.5,
                    "{mode:?} changed the voice by {} dB",
                    m.voice_change
                );
                assert!(
                    m.voice_similarity > 0.85,
                    "{mode:?} similarity {}",
                    m.voice_similarity
                );
                m
            });
        assert!(
            (10.0..16.0).contains(&light.pause_reduction),
            "light {}",
            light.pause_reduction
        );
        assert!(
            standard.pause_reduction > 20.0,
            "standard {}",
            standard.pause_reduction
        );
        assert!(
            isolation.pause_reduction > 40.0,
            "isolation {}",
            isolation.pause_reduction
        );
        // The gate never cuts into speech: isolation keeps the voice as well
        // as Standard does.
        assert!(isolation.voice_similarity > standard.voice_similarity - 0.02);
    }

    #[test]
    fn auto_volume_brings_a_quiet_voice_up_and_leaves_noise_alone() {
        let quiet: Vec<f32> = speech().iter().map(|s| s * 0.15).collect(); // about -16 dB
        let level = |auto| {
            let mut p = VoiceProcessor::new(NoiseMode::Standard, auto);
            let mut input = quiet.clone();
            input.extend_from_slice(&quiet); // 12 s, so the gain can settle
            let out = run(&mut p, &input);
            let last = &out[out.len() - SR * 4..];
            let flags = talking(
                &quiet[quiet.len() - SR * 4..]
                    .iter()
                    .map(|x| x / 0.15)
                    .collect::<Vec<_>>(),
            );
            let voiced: Vec<f32> = last
                .chunks(FRAME)
                .zip(&flags)
                .filter(|(_, &t)| t)
                .flat_map(|(c, _)| c.iter().copied())
                .collect();
            rms_db(&voiced)
        };
        let (off, on) = (level(false), level(true));
        eprintln!("quiet voice: {off:.1} dBFS without auto volume, {on:.1} with");
        assert!(on - off > 6.0, "auto volume raised it only {} dB", on - off);
        assert!((on - AGC_TARGET_DB).abs() < 6.0, "settled at {on}");

        // Steady noise alone is not mistaken for a voice to amplify.
        let mut p = VoiceProcessor::new(NoiseMode::Off, true);
        let fan = noise(SR * 6, 0.01, 5);
        let out = run(&mut p, &fan);
        assert!(rms_db(&out[SR * 4..]) - rms_db(&fan[SR * 4..]) < 3.0);
    }

    #[test]
    fn switching_modes_never_clicks() {
        let fan = noise(SR * 3, 0.05, 3);
        let mut p = VoiceProcessor::new(NoiseMode::Off, false);
        let mut out = Vec::new();
        let mut buf = Vec::new();
        for (i, chunk) in fan.chunks(480).enumerate() {
            if i == 150 {
                p.set_mode(NoiseMode::Standard);
            }
            p.process(chunk, &mut buf, None);
            out.extend_from_slice(&buf);
        }
        // No sample-to-sample jump larger than the noise itself produces.
        let max_step = |x: &[f32]| {
            x.windows(2)
                .map(|w| (w[1] - w[0]).abs())
                .fold(0.0, f32::max)
        };
        assert!(max_step(&out[SR..SR * 2]) <= max_step(&fan) * 1.2);
    }

    #[test]
    fn limiter_holds_the_ceiling() {
        let mut p = VoiceProcessor::new(NoiseMode::Off, true);
        let loud: Vec<f32> = (0..SR)
            .map(|i| 1.5 * (2.0 * std::f32::consts::PI * 300.0 * i as f32 / SR as f32).sin())
            .collect();
        let out = run(&mut p, &loud);
        assert!(out.iter().all(|x| x.abs() <= LIMIT + 1e-6 && x.is_finite()));
    }

    #[test]
    fn limiter_holds_the_ceiling_on_a_held_peak() {
        // Near the crest of a low hum, consecutive samples barely change:
        // recovering between them once let the next one through about
        // 0.00005 above the ceiling.
        let mut p = VoiceProcessor::new(NoiseMode::Off, false);
        let held: Vec<f32> = (0..SR)
            .map(|i| 3.0 * (2.0 * std::f32::consts::PI * 50.0 * i as f32 / SR as f32).sin())
            .collect();
        let out = run(&mut p, &held);
        let worst = out.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        assert!(worst <= LIMIT * (1.0 + 1e-6), "peak {worst} above {LIMIT}");
    }

    #[test]
    fn silence_stays_silent_and_finite() {
        for mode in [
            NoiseMode::Off,
            NoiseMode::Light,
            NoiseMode::Standard,
            NoiseMode::Isolation,
        ] {
            let mut p = VoiceProcessor::new(mode, true);
            let out = run(&mut p, &vec![0.0; SR * 2]);
            assert!(
                out.iter().all(|x| x.is_finite() && x.abs() < 1e-6),
                "{mode:?}"
            );
        }
    }

    #[test]
    fn levels_report_what_goes_in_and_out() {
        let levels = VoiceLevels::default();
        let mut p = VoiceProcessor::new(NoiseMode::Standard, false);
        let fan = noise(SR * 2, 0.05, 9);
        let mut buf = Vec::new();
        for chunk in fan.chunks(480) {
            p.process(chunk, &mut buf, Some(&levels));
        }
        let (input, output, voice) = levels.read();
        assert!(input > -30.0, "in {input}");
        assert!(output < input - 10.0, "out {output}");
        assert!((0.0..=1.0).contains(&voice));
    }
}
