#![deny(missing_docs)]
//! Part of `dictation`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Outbound adapters implementing the dictation ports.

pub mod media;
pub mod whisper;

pub use media::SymphoniaRecordingInspector;
pub use whisper::{OpenaiApiKey, WhisperApiBase, WhisperModel, WhisperTranscriber};
