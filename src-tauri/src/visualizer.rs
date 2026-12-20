//! Display-only analysis of the processed stereo stream. Both FFTs share one
//! history and advance every 20 ms, independently of capture fragment size.
use super::SAMPLE_RATE;
use rustfft::{num_complex::Complex32, Fft, FftPlanner};
use std::sync::Arc;

pub(super) const BARS: usize = 64;
pub(super) const HOP: usize = SAMPLE_RATE as usize / 50;
const LONG: usize = 8192;
const SHORT: usize = LONG / 2;

struct Transform {
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    bins: Vec<Complex32>,
    scratch: Vec<Complex32>,
}

impl Transform {
    fn new(planner: &mut FftPlanner<f32>, size: usize) -> Self {
        let fft = planner.plan_fft_forward(size);
        // Periodic Hann, including the one-sided amplitude correction.
        let window = (0..size)
            .map(|i| {
                let phase = std::f32::consts::TAU * i as f32 / size as f32;
                (1.0 - phase.cos()) * 2.0 / size as f32
            })
            .collect();
        Self {
            scratch: vec![Complex32::default(); fft.get_inplace_scratch_len()],
            bins: vec![Complex32::default(); size],
            fft,
            window,
        }
    }

    fn run(&mut self, history: &[f32], pos: usize) {
        let start = (pos + LONG - self.bins.len()) % LONG;
        let samples = history[start..].iter().chain(&history[..start]);
        for ((bin, weight), sample) in self.bins.iter_mut().zip(&self.window).zip(samples) {
            *bin = Complex32::new(sample * weight, 0.0);
        }
        self.fft
            .process_with_scratch(&mut self.bins, &mut self.scratch);
    }
}

pub(super) struct Analyzer {
    bass: Transform,
    main: Transform,
    // Boundaries in long FFT bins. Above the crossover only even indices
    // are used, so the two resolutions meet at exactly the same frequency.
    edges: [usize; BARS + 1],
    history: Vec<f32>,
    active: bool,
    pos: usize,
    pending: usize,
    gain_db: f32,
}

const CROSSOVER: usize = 32; // 187.5 Hz at 48 kHz

impl Analyzer {
    pub(super) fn new() -> Self {
        let mut planner = FftPlanner::new();
        let mut edges = [0; BARS + 1];
        // Logarithmic spacing from 30 Hz to 18 kHz, rounded to distinct
        // bins. Split at a shared bin to avoid gaps or double counting.
        const BASS_BARS: usize = 14;
        let mut fill = |start: usize, end: usize, low: usize, high: usize, stride: usize| {
            let mut previous = 0;
            for (i, edge) in edges[start..=end].iter_mut().enumerate() {
                let fraction = i as f32 / (end - start) as f32;
                let bin = low as f32 * (high as f32 / low as f32).powf(fraction);
                *edge = ((bin / stride as f32).round() as usize * stride).max(previous + stride);
                previous = *edge;
            }
        };
        fill(0, BASS_BARS, 5, CROSSOVER, 1);
        fill(
            BASS_BARS,
            BARS,
            CROSSOVER,
            18_000 * LONG / SAMPLE_RATE as usize,
            LONG / SHORT,
        );
        Self {
            bass: Transform::new(&mut planner, LONG),
            main: Transform::new(&mut planner, SHORT),
            edges,
            history: vec![0.0; LONG],
            active: false,
            pos: 0,
            pending: 0,
            gain_db: 0.0,
        }
    }

    pub(super) fn reset(&mut self) {
        if self.active {
            self.active = false;
            self.history.fill(0.0);
            self.pos = 0;
            self.pending = 0;
            self.gain_db = 0.0;
        }
    }

    pub(super) fn push(&mut self, stereo: &[f32]) -> Option<[f32; BARS]> {
        self.active = true;
        let mut latest = None;
        for frame in stereo.chunks_exact(2) {
            self.history[self.pos] = (frame[0] + frame[1]) * 0.5;
            self.pos = (self.pos + 1) % LONG;
            self.pending += 1;
            if self.pending == HOP {
                self.pending = 0;
                latest = Some(self.analyze());
            }
        }
        latest
    }

    fn analyze(&mut self) -> [f32; BARS] {
        self.bass.run(&self.history, self.pos);
        self.main.run(&self.history, self.pos);
        let mut levels = [0.0; BARS];
        for (level, pair) in levels.iter_mut().zip(self.edges.windows(2)) {
            let bins = if pair[0] < CROSSOVER {
                &self.bass.bins[pair[0]..pair[1]]
            } else {
                &self.main.bins[pair[0] / 2..pair[1] / 2]
            };
            let peak = bins.iter().map(|z| z.norm_sqr()).fold(0.0, f32::max);
            *level = 10.0 * peak.max(1e-12).log10();
        }
        // Aim for 90% of a 60 dB display range. Attenuate immediately on
        // peaks, recover at 6 dB/s, and never turn silence into visible noise.
        // Quiet music is lifted by 6 dB at most, so the bars still show level:
        // turning the volume down makes them lower, not briefly lower.
        let peak = levels.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        if peak > -78.0 {
            let target = (-6.0 - peak).clamp(-18.0, 6.0);
            self.gain_db = target.min(self.gain_db + 0.12);
        }
        levels.map(|db| ((db + self.gain_db + 60.0) / 60.0).clamp(0.0, 1.0) * 100.0)
    }
}
