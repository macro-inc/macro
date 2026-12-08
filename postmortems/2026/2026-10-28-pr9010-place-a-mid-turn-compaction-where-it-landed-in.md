---
pr: 9010
title: "fix(agent-fold): place a mid-turn compaction where it landed in the reply"
date: 2026-10-28
area: "agent-fold"
crates:
  - "agent_fold"
  - "folds"
  - "web"
paths:
  - "apps/web/src/features/block-agent/state/tool-groups.test.ts"
  - "crates/folds/agent_fold/src/domain/fold/control.rs"
  - "crates/folds/agent_fold/src/domain/test/fold.rs"
  - "crates/folds/agent_fold/src/domain/test/machine.rs"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(agent-fold): place a mid-turn compaction where it landed in the reply

[#9010](https://github.com/macro-inc/macro/pull/9010), merged 2026-10-28.

## Symptom

A context-compaction divider could appear after an entire agent turn even when the
summary finished between tool calls.

## Root cause

The agent fold put mid-turn compaction in a separate message with the next turn ID, and
the transcript sorted by turn.

## Fix

`crates/folds/agent_fold/src/domain/fold/control.rs` records compaction as a part at its
current position in an open turn. An inter-turn compaction remains a separate message,
and the existing tool grouping splits at the inserted part.

## How it was found

_not recorded_

## Prevention

`crates/folds/agent_fold/src/domain/test/fold.rs` and `machine.rs` cover divider
placement in batch and incremental folds.
`apps/web/src/features/block-agent/state/tool-groups.test.ts` covers splitting a tool
group at the divider.

## Prior art

None found.
