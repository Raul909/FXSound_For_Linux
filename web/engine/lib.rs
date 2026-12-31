//! A WebAssembly front for Tonelynx's audio engine.
//!
//! `audio.rs` is compiled as it is: the EQ, every effect, the limiter and the
//! crossfaded bypass behave exactly as in the app. The EQ Lab's AudioWorklet
//! (landing/assets/engine-worklet.js) calls these functions; there is no
//! JavaScript glue and no imports.
#![allow(dead_code)]

#[path = "../../src-tauri/src/audio.rs"]
mod audio;
#[path = "../../src-tauri/src/voice.rs"]
mod voice;

use audio::AudioEngine;
use voice::{NoiseMode, VoiceLevels, VoiceProcessor};

const EFFECTS: [&str; 5] = ["fidelity", "ambiance", "dynamic", "surround", "bass"];

/// A new engine at 48 kHz (the rate the app runs at), flat and powered on.
#[no_mangle]
pub extern "C" fn fx_new() -> *mut AudioEngine {
    Box::into_raw(Box::new(AudioEngine::new()))
}

/// Room for `len` samples in the module's memory, for the worklet's buffers.
#[no_mangle]
pub extern "C" fn fx_alloc(len: usize) -> *mut f32 {
    let mut buf = vec![0.0f32; len].into_boxed_slice();
    let ptr = buf.as_mut_ptr();
    std::mem::forget(buf);
    ptr
}

/// Process `frames` interleaved stereo frames from `input` into `output`.
///
/// # Safety
/// `engine` comes from [`fx_new`]; both buffers hold `frames * 2` samples.
#[no_mangle]
pub unsafe extern "C" fn fx_process(engine: *mut AudioEngine, input: *const f32, output: *mut f32, frames: usize) {
    let (engine, input, output) = unsafe {
        (
            &mut *engine,
            std::slice::from_raw_parts(input, frames * 2),
            std::slice::from_raw_parts_mut(output, frames * 2),
        )
    };
    engine.process_audio(input, output);
}

/// # Safety
/// `engine` comes from [`fx_new`].
#[no_mangle]
pub unsafe extern "C" fn fx_set_eq(engine: *mut AudioEngine, band: usize, gain: f32) {
    unsafe { &mut *engine }.set_eq_band(band, gain);
}

/// Effects by index: fidelity, ambiance, dynamic, surround, bass.
///
/// # Safety
/// `engine` comes from [`fx_new`].
#[no_mangle]
pub unsafe extern "C" fn fx_set_effect(engine: *mut AudioEngine, effect: usize, value: f32) {
    if let Some(name) = EFFECTS.get(effect) {
        unsafe { &mut *engine }.set_effect(name, value);
    }
}

/// On, or a crossfaded bypass, like the app's power button.
///
/// # Safety
/// `engine` comes from [`fx_new`].
#[no_mangle]
pub unsafe extern "C" fn fx_set_power(engine: *mut AudioEngine, on: u32) {
    unsafe { &mut *engine }.set_power(on != 0);
}

// ── The microphone processor (voice.rs), for the website's microphone demo ──

/// The voice processor and its meters.
pub struct Voice {
    processor: VoiceProcessor,
    levels: VoiceLevels,
    out: Vec<f32>,
}

fn mode(index: u32) -> NoiseMode {
    match index {
        0 => NoiseMode::Off,
        1 => NoiseMode::Light,
        3 => NoiseMode::Isolation,
        _ => NoiseMode::Standard,
    }
}

/// A voice processor: mode 0 Off, 1 Light, 2 Standard, 3 Voice isolation.
#[no_mangle]
pub extern "C" fn vx_new(mode_index: u32, auto_gain: u32) -> *mut Voice {
    Box::into_raw(Box::new(Voice {
        processor: VoiceProcessor::new(mode(mode_index), auto_gain != 0),
        levels: VoiceLevels::default(),
        out: Vec::with_capacity(4096),
    }))
}

/// Process `frames` mono samples at 48 kHz from `input` into `output`.
///
/// # Safety
/// `voice` comes from [`vx_new`]; both buffers hold `frames` samples.
#[no_mangle]
pub unsafe extern "C" fn vx_process(voice: *mut Voice, input: *const f32, output: *mut f32, frames: usize) {
    let (voice, input, output) = unsafe {
        (
            &mut *voice,
            std::slice::from_raw_parts(input, frames),
            std::slice::from_raw_parts_mut(output, frames),
        )
    };
    voice.processor.process(input, &mut voice.out, Some(&voice.levels));
    output.copy_from_slice(&voice.out[..frames]);
}

/// # Safety
/// `voice` comes from [`vx_new`].
#[no_mangle]
pub unsafe extern "C" fn vx_set(voice: *mut Voice, mode_index: u32, auto_gain: u32) {
    let voice = unsafe { &mut *voice };
    voice.processor.set_mode(mode(mode_index));
    voice.processor.set_auto_gain(auto_gain != 0);
}

/// Meters: 0 input dBFS, 1 output dBFS, 2 speech probability.
///
/// # Safety
/// `voice` comes from [`vx_new`].
#[no_mangle]
pub unsafe extern "C" fn vx_level(voice: *mut Voice, which: u32) -> f32 {
    let (input, output, speech) = unsafe { &*voice }.levels.read();
    match which {
        0 => input,
        1 => output,
        _ => speech,
    }
}
