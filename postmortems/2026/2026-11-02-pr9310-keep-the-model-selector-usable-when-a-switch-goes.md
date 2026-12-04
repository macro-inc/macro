---
pr: 9310
title: "fix(agents): keep the model selector usable when a switch goes unconfirmed"
date: 2026-11-02
area: "agents"
crates:
  - "agent_fold"
  - "folds"
  - "web"
paths:
  - "apps/web/src/features/block-agent/context/configure-session-model.ts"
  - "apps/web/src/features/block-agent/context/confirm-session-control.test.ts"
  - "apps/web/src/features/block-agent/context/confirm-session-control.ts"
  - "apps/web/src/features/block-agent/context/create-agent-session.ts"
  - "apps/web/src/lib/core/agent-session/AgentSession.test.ts"
  - "apps/web/src/lib/core/agent-session/AgentSession.ts"
  - "crates/folds/agent_fold/src/domain/speculation/test.rs"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: backfilled
---

# fix(agents): keep the model selector usable when a switch goes unconfirmed

[#9310](https://github.com/macro-inc/macro/pull/9310), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

After switching a Cursor session from Claude to a GPT model while its sandbox was waking, the model selector stayed disabled on the new model. About a minute later the toast "The agent did not confirm the selected setting" appeared, and the selector still did not recover.

The session's log shows the runtime answered `session/set_config_option` 60 ms after the request, with the new model and its effort list. Replaying those frames through the fold (new Rust test, and every resync split of them) settles the change. So the browser never folded the answer: its live feed missed rows during the wake. With the speculated change unsettled, `changingModel` kept reporting it in flight, which disables the picker, and the timeout only rejected the promise. The speculation was never taken back.

Macro tasks:
MACRO-4327

## Fix

```
set model ──► POST /control ──► speculated control (picker pending)
                 │
       10 s unanswered ──► AgentSession.refresh() ──► settled? done
       60 s unanswered ──► refresh() again ──► settled? done
                                            └─► retract speculation + toast
```

Refetching folds the log itself, so a change the runtime accepted settles with the new model list and no toast. A change the log still has not settled is retracted, so the selector falls back to the runtime's reported model and accepts another choice.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-agent/context/confirm-session-control.test.ts`
- `apps/web/src/lib/core/agent-session/AgentSession.test.ts`

## Prior art

_not recorded_
