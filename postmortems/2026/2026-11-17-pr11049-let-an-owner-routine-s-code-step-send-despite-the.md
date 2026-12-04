---
pr: 11049
title: "fix(authorization): let an owner routine's code step send despite the code-execution header"
date: 2026-11-17
area: "authorization"
crates:
  - "calendar_events"
  - "code_execution"
  - "email"
  - "macro_authorization"
paths:
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/inbound/mutation_router.rs"
  - "crates/calendar_events/src/inbound/mutation_router/test.rs"
  - "crates/code_execution/AGENTS.md"
  - "crates/email/src/inbound/axum/send_router/test.rs"
  - "crates/macro_authorization/AGENTS.md"
  - "crates/macro_authorization/src/domain/models.rs"
  - "crates/macro_authorization/src/inbound/axum/program.rs"
  - "crates/macro_authorization/src/inbound/axum/program/test.rs"
  - "docs/architecture/email.md"
severity: user-facing
source: enriched
---

# fix(authorization): let an owner routine's code step send despite the code-execution header

[#11049](https://github.com/macro-inc/macro/pull/11049), merged 2026-11-17.

## Symptom

Owner routine code steps could be refused when sending or scheduling email or creating events.

## Root cause

The execution header alone made `is_agent_run` classify signed owner routine requests as agent runs.

## Fix

Use signed attribution to distinguish owner routine runs from agent runs in `macro_authorization`. Require an explicit calendar copy for update, delete or invite operations from any program run.

## How it was found

_not recorded_

## Prevention

Update `macro_authorization/src/inbound/axum/program/test.rs`, `email/src/inbound/axum/send_router/test.rs` and `calendar_events/src/inbound/mutation_router/test.rs` for owner program behavior.

## Prior art

- [#10941](https://github.com/macro-inc/macro/pull/10941): Introduced signed routine attribution checks on person-only routes.
