---
pr: 10722
title: "fix(local): leave computer settings out of a stack without computers"
date: 2026-11-13
area: "local"
crates: []
paths:
  - "tooling/xtask/crates/xtask_local/src/local/gen_compose.rs"
  - "tooling/xtask/crates/xtask_local/src/local/gen_compose/test.rs"
severity: internal
source: backfilled
---

# fix(local): leave computer settings out of a stack without computers

[#10722](https://github.com/macro-inc/macro/pull/10722), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

`run_local --no-computers` wrote `COMPUTERS_FLEET=disabled` for agent_harness_service, which rejects that value at startup (an absent selector already means no fleet). The harness crash-looped on every such stack, and the stack's own validator flagged the key too.

## Fix

With no fleet selected, `add_computers` removes every `COMPUTERS_*` key from the harness environment. The test now seeds stale settings and checks they're gone.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
