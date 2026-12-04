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
source: enriched
---

# fix(call): leave presigned recording URLs out of a program's call record

[#11052](https://github.com/macro-inc/macro/pull/11052), merged 2026-11-17.

## Symptom

Programmatic call record reads could receive portable recording credentials.

## Root cause

The call record response included presigned recording fields for program callers as well as people.

## Fix

Omit the recording and preview URLs for program calls in `crates/call/src/inbound/axum_router.rs`. Use the access-checked recording read for program playback.

## How it was found

_not recorded_

## Prevention

Add `a_program_reads_a_call_record_without_presigned_urls` in `crates/call/src/inbound/axum_router/test.rs`.

## Prior art

- [#10987](https://github.com/macro-inc/macro/pull/10987): Restricted another form of call credential for program callers.
