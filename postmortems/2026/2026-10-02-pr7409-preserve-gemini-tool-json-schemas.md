---
pr: 7409
title: "fix(databases): preserve Gemini tool JSON schemas"
date: 2026-10-02
area: "databases"
crates:
  - "agent"
paths:
  - "crates/agent/src/model/gemini.rs"
  - "crates/agent/src/model/gemini/test.rs"
  - "crates/agent/src/model/router.rs"
severity: user-facing
source: backfilled
---

# fix(databases): preserve Gemini tool JSON schemas

[#7409](https://github.com/macro-inc/macro/pull/7409), merged 2026-10-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Gemini database tools currently pass through Rig's legacy schema converter. QueryDatabase's nullable display enum becomes an invalid empty `type`, so `/database` receives a provider 400 wrapped as HTTP 500. Recursive database view filters make that converter recursively expand references until the harness process aborts with a stack overflow.

Send tool schemas unchanged through Gemini's native `parametersJsonSchema` field in the shared completion adapter. Both streaming and ordinary completions use the adapter, preserving tool choice, provider tools, thinking settings, output limits, structured output, and message content. This fixes the crash trigger; it does not reconcile sessions already left running by a terminated process.

Validation:
- `cargo test -p agent`: 161 passed, with SQLX_OFFLINE unset and a current local test schema.
- Regression tests inspect the serialized HTTP requests for both paths, including generated nullable enum and recursive filter schemas.
- `just check` and `cargo clippy -p agent --all-features -- -D warnings`: passed.
- Bounded live Gemini smoke request with synthetic recursive, nullable enum, and empty-object tool schemas: HTTP 200.
- Additional all-target Clippy check reports two existing warnings in unchanged agent-loop tests.

Hexagonal boundary checked: this is provider transport adaptation; authorization and database policy remain in their existing domain services.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
