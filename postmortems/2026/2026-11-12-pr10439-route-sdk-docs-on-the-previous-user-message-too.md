---
pr: 10439
title: "fix(agent-inmem): route SDK docs on the previous user message too"
date: 2026-11-12
area: "agent-inmem"
crates:
  - "agent_code_mode"
  - "agent_inmem"
  - "cognition"
  - "skills"
paths:
  - "crates/agent_code_mode/AGENTS.md"
  - "crates/agent_code_mode/src/domain/documentation.rs"
  - "crates/agent_code_mode/src/domain/documentation/eval.rs"
  - "crates/agent_code_mode/src/domain/documentation/test.rs"
  - "crates/agent_inmem/AGENTS.md"
  - "crates/agent_inmem/src/domain/skill_routing/eval.rs"
  - "crates/agent_inmem/src/rig_engine.rs"
  - "crates/cognition/AGENTS.md"
  - "crates/cognition/src/domain.rs"
  - "crates/cognition/src/domain/test.rs"
  - "crates/skills/src/domain/selection.rs"
  - "crates/skills/src/domain/selection/test.rs"
severity: user-facing
source: enriched
---

# fix(agent-inmem): route SDK docs on the previous user message too

[#10439](https://github.com/macro-inc/macro/pull/10439), merged 2026-11-12.

## Symptom

Short follow-up prompts could lose the SDK docs selected for the previous turn, making the agent search for tools again.

## Root cause

SDK documentation routing ranked candidates against only the newest user message.

## Fix

Move `RoutingRequest` into the shared cognition domain and have `drive_turn` pass it to both skill and SDK documentation routing. Include the previous user message when building the SDK routing input.

## How it was found

_not recorded_

## Prevention

Update the SDK documentation routing tests and eval cases for the shared request shape.

## Prior art

None found.
