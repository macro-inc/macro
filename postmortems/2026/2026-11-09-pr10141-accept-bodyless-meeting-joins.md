---
pr: 10141
title: "fix(calls): accept bodyless meeting joins"
date: 2026-11-09
area: "calls"
crates:
  - "call"
paths:
  - "crates/call/AGENTS.md"
  - "crates/call/src/inbound/axum_router/meetings.rs"
  - "crates/call/src/inbound/axum_router/test.rs"
  - "docs/agent-guide/calls.md"
severity: user-facing
source: enriched
---

# fix(calls): accept bodyless meeting joins

[#10141](https://github.com/macro-inc/macro/pull/10141), merged 2026-11-09.

## Symptom

Signed-in users opening instant or scheduled call links got HTTP 400 when joining.

## Root cause

The optional JSON extractor in `crates/call/src/inbound/axum_router/meetings.rs` tried to parse an empty body because the browser declared JSON.

## Fix

Use `MeetingJoinBody` to accept an empty body before parsing. Keep validation and limits for nonempty SDK requests and preserve the existing browser join behavior.

## How it was found

_not recorded_

## Prevention

`call/src/inbound/axum_router/test.rs` covers empty browser requests, flag and credential variations, SDK settings, malformed bodies, size limits, and the optional-body schema.

## Prior art

None found.
