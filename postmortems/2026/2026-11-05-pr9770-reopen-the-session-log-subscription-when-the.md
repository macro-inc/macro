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
source: enriched
---

# fix(agents): reopen the session log subscription when the server ends it

[#9770](https://github.com/macro-inc/macro/pull/9770), merged 2026-11-05.

## Symptom

An open agent session could stop receiving live events, leaving model or configuration changes waiting for a later log reread.

## Root cause

`followAppended` refetched once after a subscription error without resubscribing and did not handle clean completion.

## Fix

`agent-session/log.ts` reopens the subscription with bounded backoff and overlaps recovery reads. `confirm-session-control.ts` distinguishes a confirmation delivered during a reread from one delivered by the live feed.

## How it was found

Production traces showed the harness publishing events after the browser had stopped following them.

## Prevention

`apps/web/src/lib/queries/agent-session/log.test.ts` and `apps/web/src/features/block-agent/context/confirm-session-control.test.ts` cover subscription recovery and confirmation attribution.

## Prior art

- [#9310](https://github.com/macro-inc/macro/pull/9310): Added the fallback rereads that exposed the missing live events.
