---
pr: 3179
title: "fix(call): call transcription voice"
date: 2026-05-11
area: "call"
crates: []
paths:
  - "agents/transcription/transcriber.py"
  - "rust/cloud-storage/call/src/domain/ports.rs"
  - "rust/cloud-storage/call/src/domain/service.rs"
  - "rust/cloud-storage/call/src/outbound/pg_call_repo.rs"
  - "rust/cloud-storage/call/src/outbound/pg_call_repo/test.rs"
  - "rust/cloud-storage/call/src/outbound/pg_voice_repo.rs"
  - "rust/cloud-storage/call/src/outbound/pg_voice_repo/test.rs"
severity: user-facing
source: enriched
---

# fix(call): call transcription voice

[#3179](https://github.com/macro-inc/macro/pull/3179), merged 2026-05-11.

## Symptom

Repeated finalized utterances from one speaker could receive different voice IDs in a call transcript.

## Root cause

The transcript ingest path in `call/src/domain/service.rs` attempted to upsert each embedding without first checking for a voice already attached to the diarized speaker.

## Fix

Ingest looks up a voice ID for the speaker and call before falling back to an embedding upsert. The Postgres lookup favors the diarized speaker ID when present, and upsert failures are logged without blocking ingest.

## How it was found

_not recorded_

## Prevention

`rust/cloud-storage/call/src/outbound/pg_call_repo/test.rs` adds a check for diarized speaker lookup. The diff also updates `rust/cloud-storage/call/src/outbound/pg_voice_repo/test.rs`.

## Prior art

None found.
