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
source: enriched
---

# fix(agent): skip the fast opening line in sessions with their own instructions

[#13489](https://github.com/macro-inc/macro/pull/13489), merged 2026-12-03.

## Symptom

An agent with custom instructions could show a generic opening line that contradicted its eventual reply.

## Root cause

The fast opener ran on eligible streamed turns without receiving the session's custom instructions.

## Fix

Have `opens_replies` exclude sessions with instructions in `crates/agent_inmem/src/rig_engine.rs`. Tell the reply model that no opening line preceded its response while preserving the shared prompt prefix.

## How it was found

A reported custom-agent session showed the contradictory acknowledgement before the instructed answer.

## Prevention

Add `a_session_with_instructions_gets_no_opening_line` in `crates/agent_inmem/src/outbound/rig_engine/test.rs`.

## Prior art

None found.
