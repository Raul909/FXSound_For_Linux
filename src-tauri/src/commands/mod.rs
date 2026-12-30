//! What the window can ask of the backend: each function here is called from
//! the page with `invoke("command_name", { args })`.
//!
//! None of them talks to the audio server: synchronous commands run on the GTK
//! main thread, and a blocking audio-server query there froze the window (#510).

pub mod configuration;
mod file_dialog;
pub mod microphone;
pub mod options;
pub mod presets;
pub mod sound;
