---
pr: 9770
title: "fix(agents): reopen the session log subscription when the server ends it"
date: 2026-11-05
area: "agents"
crates:
  - "agent_session_realtime"
  - "complete_graph"
  - "web"
paths:
  - "apps/web/src/features/block-agent/context/confirm-session-control.test.ts"
  - "apps/web/src/features/block-agent/context/confirm-session-control.ts"
  - "apps/web/src/lib/core/agent-session/load-telemetry.ts"
  - "apps/web/src/lib/queries/agent-session/log.test.ts"
  - "apps/web/src/lib/queries/agent-session/log.ts"
  - "crates/agent_session_realtime/AGENTS.md"
  - "crates/complete_graph/src/schema.rs"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: backfilled
---

# fix(agents): reopen the session log subscription when the server ends it

[#9770](https://github.com/macro-inc/macro/pull/9770), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

Follow-up to #9310, which made an unconfirmed model or config change reread the log after 10 s and 60 s. Over the last week in production, `agent.session.confirm_control` settled by reread 3 times in 34 (plus one more that waited on its reread and then reached 18.5 s). That is not rare, so the live feed was dropping the runtime's answer.

Traces of those sessions show the harness published the answer and DSS received it and fanned it out. The browser was no longer subscribed. Two things in the web watch cause this:

- When the `agentSessionLogAppended` subscription ends with an error, `followAppended` refetches once and never subscribes again. The server ends it by design when a subscriber falls behind (a wake's `session/load` replay is a burst of runs). The transport also ends it on auth closes and Soup client swaps.
- When the subscription ends *without* an error, nothing notices at all.

Either way the open session hears nothing more until it is reopened, so a control answered after that only settles through the reread. In one affected tab, an earlier prompt's first text also arrived through a refetch, 88 s late.

MACRO-4578

## Fix

```
before:  subscription ends ──> gap() ──> one refetch ──> (no live feed until reopened)
after:   subscription ends ──> reopen (0s, then 1/3/10/30s while it keeps ending)
                                 └─> gap() ──> refetch overlapping the new subscription
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-agent/context/confirm-session-control.test.ts`
- `apps/web/src/lib/queries/agent-session/log.test.ts`

## Prior art

_not recorded_
