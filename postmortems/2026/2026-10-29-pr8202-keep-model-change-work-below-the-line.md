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
source: enriched
---

# fix(agent-session): keep model-change work below the line

[#8202](https://github.com/macro-inc/macro/pull/8202), merged 2026-10-29.

## Symptom

Resuming an agent session could show a spurious model change and a Working badge. After
a real user model change, later output could sort above the change line.

## Root cause

The fold emitted an in-transcript control for session-applied selection and kept the
current turn ID when a user selected a model.

## Fix

`crates/folds/agent_fold/src/domain/fold/control.rs` omits session-applied selections
from the transcript and closes the current turn on a user model change.
`apps/web/src/features/block-agent/state/live-turn.ts` treats a trailing model-change
line as a turn boundary.

## How it was found

_not recorded_

## Prevention

`crates/folds/agent_fold/src/domain/test/fold.rs` tests output order and session-applied
changes. `apps/web/src/features/block-agent/state/live-turn.test.ts` covers the trailing
model-change boundary.

## Prior art

None found.
