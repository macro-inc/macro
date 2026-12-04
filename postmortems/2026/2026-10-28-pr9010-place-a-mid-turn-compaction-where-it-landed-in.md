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
source: backfilled
---

# fix(agent-fold): place a mid-turn compaction where it landed in the reply

[#9010](https://github.com/macro-inc/macro/pull/9010), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

A context summary that finishes while a tool is running (the in-memory agent starts one in the background at 60% of the window) was folded into a separate message with the next turn id. The transcript sorts by turn, so the "Context compacted" divider ended up below the whole turn: under the call that was still running, and under every step the agent took after the summary. The page and a reload showed the same wrong order, because both use the same fold.

MACRO-01a17930-1576-7c66-91c2-01c6128ca780

## Fix

- `agent_fold`: when a turn is open, the compaction now becomes a part of that turn's agent message, placed after whatever the agent had produced when the summary landed. If the agent hasn't produced anything yet (a summary the turn waited for), the compaction starts the reply. A compaction between turns is still a message of its own.
- The web transcript already splits a tool group at any non-tool part, so the running group now splits around the divider. The frontend didn't need to change. I added a `segmentParts` test to pin that split.
- Tests: the incremental machine (live) and the batch fold (reload) both put the divider between the interrupted call and the next one, and give identical output. The existing compaction test asserted the old order, so I updated it.
- Updated the agent guide (`docs/agent-guide/ai-chat.md`) to say where the divider appears.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-agent/state/tool-groups.test.ts`

## Prior art

_not recorded_
