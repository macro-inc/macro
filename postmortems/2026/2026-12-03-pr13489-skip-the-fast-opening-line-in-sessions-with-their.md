---
pr: 13489
title: "fix(agent): skip the fast opening line in sessions with their own instructions"
date: 2026-12-03
area: "agent"
crates:
  - "agent_inmem"
paths:
  - "crates/agent_inmem/AGENTS.md"
  - "crates/agent_inmem/src/outbound/rig_engine/test.rs"
  - "crates/agent_inmem/src/rig_engine.rs"
severity: user-facing
source: backfilled
---

# fix(agent): skip the fast opening line in sessions with their own instructions

[#13489](https://github.com/macro-inc/macro/pull/13489), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

A custom agent's reply opened with a generic acknowledgement from the fast opening-line model, which its own reply then contradicted.

## Fix

Sessions with their own instructions no longer race the fast opening line, since that model never reads them, and their model is told no line precedes its reply.

## How it was found

_not recorded_

## Prevention

Added `a_session_with_instructions_gets_no_opening_line` (opener gating, and the `NOT_OPENED` note in the prompt without changing the cached shared block). `cargo test -p agent_inmem` passes.

## Prior art

_not recorded_
