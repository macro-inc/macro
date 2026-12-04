---
pr: 8973
title: "fix(codex-fold): end turns when a background command finishes late"
date: 2026-10-29
area: "codex-fold"
crates:
  - "agent_fold"
  - "claude_fold"
  - "codex_fold"
  - "coding_agent_worker"
  - "folds"
paths:
  - "crates/coding_agent_worker/src/herdr/acp_agent.rs"
  - "crates/coding_agent_worker/src/herdr/acp_agent/test.rs"
  - "crates/folds/README.md"
  - "crates/folds/agent_fold/src/domain/transcript.rs"
  - "crates/folds/claude_fold/src/test.rs"
  - "crates/folds/codex_fold/fixtures/background_command.jsonl"
  - "crates/folds/codex_fold/fixtures/conversation.jsonl"
  - "crates/folds/codex_fold/src/lib.rs"
  - "crates/folds/codex_fold/src/test.rs"
severity: user-facing
source: backfilled
---

# fix(codex-fold): end turns when a background command finishes late

[#8973](https://github.com/macro-inc/macro/pull/8973), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

Native Codex sessions in macrod (Codex in herdr) kept showing **Working** after
Codex had finished its turn. MACRO-01a17ebe-6e85-7970-bf97-d463f205f846

The task's starting theory was that Codex never reports a stop reason. That
turned out to be wrong for this path. macrod already sends
`_session/turn_complete` for every `task_complete`/`turn_aborted`, and answers
Macro prompts with a `stopReason`. The real cause shows up in Codex rollouts
themselves: a **background command** (a dev server, `gh pr checks --watch`, a
type-check piped to a file) logs its `item_completed` *after* the
`task_complete` of the turn that started it. It still carries that finished
turn's `turn_id`. macrod's observer forwarded it as a `tool_call` update with
no turn end after it. The fold opened an unprompted turn for it, and nothing
ever closed that turn, so `turn_state` stayed `running` until the next prompt.

Across recent local rollouts, 97 command completions landed outside any
`task_started` … `task_complete` window.

## Fix

```
rollout                         before                    after
task_started                    -                         (turn open)
item_completed (tool)           session/update            session/update
task_complete                   turn_complete             turn_complete
item_completed (late tool)      session/update  → Running session/update
                                                          turn_complete  → Idle
```

`CodexLog` tracks whether Codex has a turn open: `task_started` opens one, and
`task_complete`/`turn_aborted` closes it. An item that completes while no turn
is open becomes a new `LogEvent::LateUpdate`. macrod sends it and ends the
turn right after it, so the command result stays visible and the fold returns
to Idle. The exception is a Macro prompt that is already waiting for Codex's
next turn: the item joins that prompt's turn, and only the prompt's own
`task_complete` answers it. This also covers `session/load` replay, where a
late item at the end of the history used to leave the replayed tail open.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
