---
pr: 14214
title: "fix(agent-code-mode): derive the attached-skill budget test from real doc sizes"
date: 2026-12-06
area: "agent-code-mode"
crates:
  - "agent_code_mode_core"
paths:
  - "crates/ai/code_mode/agent_code_mode/core/src/documentation.rs"
  - "crates/ai/code_mode/agent_code_mode/core/src/documentation/test.rs"
severity: ci
source: written
---

# fix(agent-code-mode): derive the attached-skill budget test from real doc sizes

[#14214](https://github.com/macro-inc/macro/pull/14214), merged _not yet_.

## Symptom

Main Tests' `Cloud Storage / test` job failed on every main commit:
`the_attached_skill_leaves_byte_budgets_to_the_entities` panicked with
"only 2 entities fit beside the skill" (left 2, right 3).

## Root cause

The test routed a fixed entity set (`routines`, `tasks`, `channels`) through
the real 48 KiB routed-prompt cap, using the real generated SDK docs. It
needed the three sections to fit the cap and also to overflow it once the
attached skill was added. That window was a few KiB wide. SDK changes since
the last fixture adjustment grew the catalog and those sections past the cap,
so only two entities fit. The budget code itself was correct: the skill was
still not counted.

## Fix

Pulled the two fitting loops out of `select_documentation` and
`documentation_for_task` into `routed_sections` and `task_entities`, which
take the budget as a parameter. The test now sets each budget to exactly what
the three entities take, computed from the real generated docs. It checks that
all three fit with the skill attached, and that one byte less drops the last
entity. That proves the budget is exact and the skill isn't counted, however
large the SDK grows.

## How it was found

Failing Main Tests run on main.

## Prevention

The test no longer depends on how the SDK docs' size compares with the
production caps, so SDK growth can't break it again.

## Prior art

- #11536: the same test broke the same way. The fixture set was swapped to
  one that fit again.
- #11547: the same fix for the 32 KiB task half, plus a comment about fixture
  drift. Re-picking fixtures postponed the failure but didn't prevent it.
