---
pr: 8202
title: "fix(agent-session): keep model-change work below the line"
date: 2026-10-29
area: "agent-session"
crates:
  - "agent_fold"
  - "folds"
  - "web"
paths:
  - "apps/web/src/features/block-agent/state/live-turn.test.ts"
  - "apps/web/src/features/block-agent/state/live-turn.ts"
  - "crates/folds/agent_fold/AGENTS.md"
  - "crates/folds/agent_fold/src/domain/fold/control.rs"
  - "crates/folds/agent_fold/src/domain/test/fold.rs"
  - "crates/folds/agent_fold/src/domain/test/snapshots/agent_fold__domain__test__real_recordings__real_fixtures_fold_to_their_pinned_snapshot@command_invocation.jsonl.snap"
  - "crates/folds/agent_fold/src/domain/test/snapshots/agent_fold__domain__test__real_recordings__real_fixtures_fold_to_their_pinned_snapshot@plan_todo.jsonl.snap"
  - "crates/folds/agent_fold/src/domain/test/snapshots/agent_fold__domain__test__real_recordings__real_fixtures_fold_to_their_pinned_snapshot@real_multi_turn.jsonl.snap"
  - "crates/folds/agent_fold/src/domain/test/snapshots/agent_fold__domain__test__real_recordings__real_fixtures_fold_to_their_pinned_snapshot@resumed_no_prompt.jsonl.snap"
  - "crates/folds/agent_fold/src/domain/test/snapshots/agent_fold__domain__test__real_recordings__real_fixtures_fold_to_their_pinned_snapshot@subagent_claude_code.jsonl.snap"
  - "crates/folds/agent_fold/src/testing.rs"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: backfilled
---

# fix(agent-session): keep model-change work below the line

[#8202](https://github.com/macro-inc/macro/pull/8202), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

A session-applied model selection (create, resume, reconnect) was folded as a user control. That drew a "Model set to …" line under the loaded history, left the previous turn live, and parked "Working" below the line — so it looked like the user had switched models and the old turn was still running above the divider.

A user-issued model change after a prompt kept the reply on the prompt's turn id. The transcript sorts by turn, so later chunks rendered **above** the line.

[Model set to Opus 5.5 with prior-turn work still above the line and Working below it](https://cursor.com/agents/bc-e6ae09b0-770d-495e-9d77-2ccab9da038e/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fmodel-change-before.png)

## Fix

```
before:  [prompt turn 0] [agent work turn 0] [Model set to … turn 1] [Working]
after:   history with no session-applied line
         or, for a real user switch: [prompt] [work before] [Model set to …] [work after]
```

- A `set_model` with no `user_id` is the session applying its own model. It updates metadata and is not a transcript line.
- A user-issued `set_model` closes the open turn so later agent output gets a new turn id and sorts below the line.
- The live-turn helper no longer treats the turn behind a trailing model change as in flight.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-agent/state/live-turn.test.ts`

## Prior art

_not recorded_
