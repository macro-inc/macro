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
source: enriched
---

# fix(call): refuse minting a meeting link for a call to an agent's program

[#11057](https://github.com/macro-inc/macro/pull/11057), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

The call record link endpoint lacked an explicit restriction on creating guest meeting links from agent programs and bots.

## Fix

`axum_router.rs` applies `refuse_program_link` to the meeting link route. Program and bot requests receive a denial directing them to the interactive share flow.

## How it was found

_not recorded_

## Prevention

`crates/call/src/inbound/axum_router/test.rs` adds meeting-link authorization cases.

## Prior art

- [#10987](https://github.com/macro-inc/macro/pull/10987): restricted a related call credential path for programs.
