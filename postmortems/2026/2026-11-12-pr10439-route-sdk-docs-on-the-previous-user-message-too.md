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
source: backfilled
---

# fix(agent-inmem): route SDK docs on the previous user message too

[#10439](https://github.com/macro-inc/macro/pull/10439), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

SDK doc routing for code-mode agent turns ranked entities on the latest user message only. A follow-up such as "yes" or "now do the same for the other one" selected no entities, so the model lost the SDK docs it had used the turn before and went looking for tools instead. Skill routing already reads the previous user message for this reason.

## Fix

- `RoutingRequest { latest, previous }` moves from `skills` (`SkillRequest`) to `cognition::domain`, which both routers already use, with one `decision_input` that builds Jev's input. `drive_turn` builds one request and passes it to both skill and SDK doc routing.
- SDK doc routing now sends the previous user message as `previousRequest`, like skill routing. `DescribeCodeTools`' task path has no conversation and sends none.
- Both messages are clipped at skill routing's existing 8000-character limit.
- Tests: a follow-up "now do the same for the other one" after a booking-link request loads the calendar entity's docs (it fails without the previous message), and the shared input's keys and clipping.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
