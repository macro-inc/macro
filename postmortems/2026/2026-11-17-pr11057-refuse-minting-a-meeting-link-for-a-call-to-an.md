---
pr: 11057
title: "fix(call): refuse minting a meeting link for a call to an agent's program"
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

# fix(call): refuse minting a meeting link for a call to an agent's program

[#11057](https://github.com/macro-inc/macro/pull/11057), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

`POST /call/record/{id}/link` gets or creates a shareable meeting for an existing call. Anyone holding the meeting link can join that call as a guest. A code-mode program could mint one for a call it can see and hand the link out.

## Fix

- A route layer on that route refuses with 403:
  - a credential signed for an agent or a routine run, or a request with the code-mode header (`macro_authorization::is_program_run`);
  - a bot.

  A credential that does not verify is rejected by the layer. The message tells the user to share the call from Macro.
- The SDK's `CallRecord.meeting()` doc states the refusal, and `crates/call/AGENTS.md` notes it.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
