---
pr: 9164
title: "fix(agent): stop counting tool auto-loads against the invalid-call budget"
date: 2026-10-29
area: "agent"
crates:
  - "agent"
paths:
  - "crates/agent/src/hook.rs"
  - "crates/agent/src/model/router.rs"
  - "crates/agent/src/test/agent_loop/test_tool_search.rs"
severity: user-facing
source: backfilled
---

# fix(agent): stop counting tool auto-loads against the invalid-call budget

[#9164](https://github.com/macro-inc/macro/pull/9164), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

Agent turns fail with `UnknownToolCall` for real deferred tools (e.g. `GetEntityProperties`, `ListTeamMembers`). rig counts every invalid-tool-call retry against one budget for the whole run and never resets it, so our budget of 2 also covered successful auto-loads. The third unloaded-but-valid tool in a turn killed it. Prod shows ~1,400 successful auto-loads a week and 23 turns lost this way in 7 days.

## Fix

- The stream bridge owns the budget: only names missing from the searchable catalog count against `MAX_UNKNOWN_TOOL_CALL_RETRIES` (2); past it the bridge fails the run with `UnknownToolCall`, as before.
- rig's own limit is unbounded; auto-loads stay bounded by multi-turn depth, which every retry consumes.
- Tests: one turn auto-loading three distinct catalog tools succeeds; repeated hallucinated names still fail after the budget.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/agent/src/test/agent_loop/test_tool_search.rs`

## Prior art

_not recorded_
