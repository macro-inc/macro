#![deny(missing_docs)]
//! Part of `call`: the outbound adapters behind the core's ports: storage, queues and external clients.

/// AI-backed summarizer implementing [`CallSummarizer`](call_core::ports::CallSummarizer).
pub mod ai_call_summarizer;
/// Channel thread roots implementing [`ChannelThreads`](call_core::ports::ChannelThreads).
pub mod channel_threads;
/// LiveKit RTC client adapter implementing [`CallRtcClient`](call_core::ports::CallRtcClient).
pub mod livekit_rtc_client;
/// Postgres-backed repository implementing [`CallRepository`](call_core::ports::CallRepository).
pub mod pg_call_repo;
/// Atomic import persistence and owner-scoped reads.
pub mod pg_imported_call_repo;
/// Postgres-backed repository implementing [`VoiceRepository`](call_core::ports::VoiceRepository).
pub mod pg_voice_repo;
/// Per-caller remote flag for explicit programmatic call routes.
pub mod programmatic_calls;
/// S3-backed recording storage implementing [`RecordingStorage`](call_core::ports::RecordingStorage).
pub mod s3_recording_storage;
