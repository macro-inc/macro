---
pr: 7812
title: "fix(agent): opener never says the assistant can't see the user's data"
date: 2026-10-08
area: "agent"
crates:
  - "agent_inmem"
paths:
  - "crates/agent_inmem/src/outbound/rig_engine/opener.rs"
severity: user-facing
source: backfilled
---

# fix(agent): opener never says the assistant can't see the user's data

[#7812](https://github.com/macro-inc/macro/pull/7812), merged 2026-10-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

- `cargo test -p agent_inmem --lib` (117) and `cargo fmt --all -- --check`.
- The prompt checks above, run against the OpenAI API with the prompt exactly as `opener.rs` renders it.

## Prior art

_not recorded_
