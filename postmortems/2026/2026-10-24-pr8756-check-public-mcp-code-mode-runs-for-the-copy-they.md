---
pr: 8756
title: "fix(calendar): check public MCP code-mode runs for the copy they change"
date: 2026-10-24
area: "calendar"
crates:
  - "calendar_events"
  - "code_execution"
paths:
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/inbound/mutation_router.rs"
  - "crates/calendar_events/src/inbound/mutation_router/test.rs"
  - "crates/code_execution/AGENTS.md"
  - "crates/code_execution/README.md"
  - "crates/code_execution/src/outbound/deno/bootstrap.mjs"
  - "crates/code_execution/src/outbound/deno/test.rs"
severity: user-facing
source: enriched
---

# fix(calendar): check public MCP code-mode runs for the copy they change

[#8756](https://github.com/macro-inc/macro/pull/8756), merged 2026-10-24.

## Symptom

Public MCP code-mode calendar updates could proceed without confirming the intended copy when the meeting existed in several inboxes.

## Root cause

Calendar mutation routes recognized in-app agent tokens but did not recognize public code-mode requests authenticated with user credentials.

## Fix

Identify SDK requests from the code-mode runtime in `crates/code_execution/src/outbound/deno/bootstrap.mjs`. Apply the same calendar copy confirmation check to those requests in `calendar_events/src/inbound/mutation_router.rs`.

## How it was found

_not recorded_

## Prevention

Extend route and SDK bootstrap tests in `mutation_router/test.rs` and `code_execution/src/outbound/deno/test.rs`.

## Prior art

- [#8754](https://github.com/macro-inc/macro/pull/8754): Added explicit copy selection for in-app agent calendar mutations.
