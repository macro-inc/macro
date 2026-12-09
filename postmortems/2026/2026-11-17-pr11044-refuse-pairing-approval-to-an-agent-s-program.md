---
pr: 11044
title: "fix(harnesses): refuse pairing approval to an agent's program"
date: 2026-11-17
area: "harnesses"
crates:
  - "harnesses"
  - "sdk"
paths:
  - "Cargo.lock"
  - "crates/harnesses/AGENTS.md"
  - "crates/harnesses/Cargo.toml"
  - "crates/harnesses/src/inbound/axum_router.rs"
  - "crates/harnesses/src/inbound/axum_router/test.rs"
  - "packages/sdk/src/entities/harnesses/pairing.ts"
severity: user-facing
source: enriched
---

# fix(harnesses): refuse pairing approval to an agent's program

[#11044](https://github.com/macro-inc/macro/pull/11044), merged 2026-11-17.

## Symptom

The harness pairing approval route could accept a program identity where approval requires a person.

## Root cause

`approve_pairing_handler` checked scoped sessions without enforcing the shared program-identity guard.

## Fix

Use `is_program_run` in the harness pairing handler and return forbidden for program approvals. Operator approvals remain available.

## How it was found

_not recorded_

## Prevention

Added approval authorization coverage in `harnesses/src/inbound/axum_router/test.rs`.

## Prior art

None found.
