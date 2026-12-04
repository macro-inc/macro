---
pr: 11052
title: "fix(call): leave presigned recording URLs out of a program's call record"
date: 2026-11-17
area: "call"
crates:
  - "call"
  - "sdk"
paths:
  - "crates/call/AGENTS.md"
  - "crates/call/src/inbound/axum_router.rs"
  - "crates/call/src/inbound/axum_router/test.rs"
  - "packages/sdk/src/entities/calls/call-record.ts"
severity: user-facing
source: backfilled
---

# fix(call): leave presigned recording URLs out of a program's call record

[#11052](https://github.com/macro-inc/macro/pull/11052), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

`GET /call/record/{id}` returns presigned recording and preview URLs. Each is a bearer secret until it expires. A code-mode program could read one and hand it to anyone, outside Macro's access checks.

## Fix

- For a program, the record comes back without `recordingUrl` and `recordingPreviewUrl`. A program here means a credential signed for an agent or a routine run, or a request with the code-mode header (`macro_authorization::is_program_run`). A person's response is unchanged.
- A program still reads the recording, through `CallRecord.recording.bytes()` (the Macro-hosted `GET /call/record/{id}/recording`), which checks access on every request.
- The SDK field docs and the crate's `AGENTS.md` say so.

Red/green: `a_program_reads_a_call_record_without_presigned_urls` failed against a pass-through stub, because the program kept the URLs. It passes now, and a person keeps them.

The test covers the function the handler calls. A router-level test was not possible with this crate's test setup: the call-access extractor needs a real entity-access store, so it returns 500 here.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
