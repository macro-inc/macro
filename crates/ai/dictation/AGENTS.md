# dictation

## What it is

Backs voice dictation in document and chat composers: private, transient
audio transcription that validates a recording, transcribes it via Whisper,
and returns text — nothing is stored.

## Start here

- `core/src/service.rs`: the transcription use case (`DictationServiceImpl`).
- `core/src/models.rs`: `Recording`/`Transcript` value objects and limits
  (`MAX_AUDIO_BYTES`, `MAX_AUDIO_DURATION`).
- `core/src/ports.rs`: `TranscriptionProvider` / `RecordingInspector` traits.
- `outbound/src/whisper.rs`: the OpenAI Whisper adapter.
- `inbound/src/axum_router.rs`: the authenticated, rate-limited HTTP endpoint.

## Scope

- Owns: recording validation, format/duration limits, and the HTTP endpoint
  used by `document_storage_service`'s composers.
- Not here: AI usage accounting (`ai_usage`, a dependency) or any persisted
  transcript storage — this crate does not persist audio or text.

## Boundaries

- Depends on: `ai_usage`, `macro_authorization` + `rate_limit` (inbound
  feature), `async-openai` + `opus-pure`/`symphonia` (outbound feature).
- Used by: `document_storage_service`.

## Recipes

- Swap or tune the transcription provider: `outbound/src/whisper.rs` →
  `core/src/ports.rs` (if the port signature changes) → its `test.rs`.
- Change validation limits: `core/src/models.rs` → `core/src/service.rs`.

## Checks

- `cargo test -p dictation_core -p dictation_inbound -p dictation_outbound` (no database; pure
  unit/HTTP tests with `wiremock`).

## Related

- Rules: `.agents/rules/rust/architecture.md`
