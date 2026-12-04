---
pr: 3003
title: "fix(call): adjust transcript/recording times to reduce delay in playback sync"
date: 2026-05-01
area: "call"
crates: []
paths:
  - "agents/transcription/transcriber.py"
  - "js/app/packages/service-clients/service-storage/generated/schemas/index.ts"
  - "js/app/packages/service-clients/service-storage/generated/schemas/transcriptSegmentRequest.ts"
  - "js/app/packages/service-clients/service-storage/generated/schemas/transcriptSegmentRequestStreamStartedAt.ts"
  - "js/app/packages/service-clients/service-storage/generated/zod.ts"
  - "js/app/packages/service-clients/service-storage/openapi.json"
  - "rust/cloud-storage/.sqlx/query-c370c41d4e1fd496016a5689da4ca6dd9e6af7a364499871944691b3dfee5a09.json"
  - "rust/cloud-storage/.sqlx/query-f740b3f09ab349c876e1c7d8e42ad59600be3ea7f6f3db61fcc3045330a20f39.json"
  - "rust/cloud-storage/call/src/domain/models.rs"
  - "rust/cloud-storage/call/src/outbound/pg_call_repo.rs"
  - "rust/cloud-storage/call/src/outbound/pg_call_repo/test.rs"
severity: user-facing
source: enriched
---

# fix(call): adjust transcript/recording times to reduce delay in playback sync

[#3003](https://github.com/macro-inc/macro/pull/3003), merged 2026-05-01.

## Symptom

Transcript segments could be offset from their corresponding audio in a call recording.

## Root cause

The recording timeline used the `egress_started` webhook time, which preceded the first audio reaching the transcription stream.

## Fix

`transcriber.py` sends the first-audio timestamp for each participant with transcript segments. `pg_call_repo.rs` uses the earliest stream start to correct the recording anchor.

## How it was found

_not recorded_

## Prevention

`rust/cloud-storage/call/src/outbound/pg_call_repo/test.rs` updates the transcript request fixtures for the new optional stream-start timestamp.

## Prior art

None found.
