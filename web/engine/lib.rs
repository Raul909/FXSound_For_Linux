//! A WebAssembly front for FXSound's audio engine.
//!
//! `audio.rs` is compiled as it is: the EQ, every effect, the limiter and the
//! crossfaded bypass behave exactly as in the app. The EQ Lab's AudioWorklet
//! (landing/assets/engine-worklet.js) calls these functions; there is no
//! JavaScript glue and no imports.
#![allow(dead_code)]

#[path = "../../src-tauri/src/audio.rs"]
mod audio;

use audio::AudioEngine;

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
