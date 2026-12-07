# call_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`call`](../AGENTS.md).

## Map

- `ai_call_summarizer`: AI-backed summarizer implementing `CallSummarizer`.
- `channel_threads`: Channel thread roots implementing `ChannelThreads`.
- `livekit_rtc_client`: LiveKit RTC client adapter implementing `CallRtcClient`.
- `pg_call_repo`: Postgres-backed repository implementing `CallRepository`.
- `pg_imported_call_repo`: Atomic import persistence and owner-scoped reads.
- `pg_voice_repo`: Postgres-backed repository implementing `VoiceRepository`.
- `programmatic_calls`: Per-caller remote flag for explicit programmatic call routes.
- `s3_recording_storage`: S3-backed recording storage implementing `RecordingStorage`.

## Boundaries

  Internal variant. Typed team-share outcomes remain unchanged. Enrollment
  integration coverage uses a default-off core test wrapper and unchanged fixtures.
- Archive and delete append a call-root change through `channel_change_db_utils`.
