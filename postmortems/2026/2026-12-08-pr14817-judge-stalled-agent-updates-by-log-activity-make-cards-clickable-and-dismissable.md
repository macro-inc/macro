---
pr: 14817
title: "fix(agents): judge stalled agent updates by log activity, make cards clickable and dismissable"
date: 2026-12-08
area: "agents"
crates:
  - "web"
  - "agent_session_core"
  - "agent_session_inbound"
paths:
  - "apps/web/src/features/agents-view/views/NewChatPage.tsx"
  - "apps/web/src/features/agent-updates/components/AgentUpdateCard.tsx"
  - "apps/web/src/features/agent-updates/core/agent-update.test.ts"
  - "apps/web/src/features/agent-updates/core/agent-update.ts"
  - "apps/web/src/features/agent-updates/primitives/create-agent-updates.test.ts"
  - "apps/web/src/features/agent-updates/primitives/create-agent-updates.ts"
  - "apps/web/src/features/agent-updates/primitives/dismissed-updates.ts"
  - "apps/web/src/features/agent-updates/views/AgentUpdatesStack.tsx"
  - "apps/web/src/lib/queries/agent-session/keys.ts"
  - "apps/web/src/lib/queries/agent-session/updates.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/client.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/client.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/generated/schemas/listAgentSessionUpdatesParams.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/openapi.json"
  - "crates/ai/sessions/agent_session/core/src/updates.rs"
  - "crates/ai/sessions/agent_session/core/src/updates/test.rs"
  - "crates/ai/sessions/agent_session/inbound/src/axum_router/test/updates.rs"
  - "crates/ai/sessions/agent_session/inbound/src/axum_router/updates.rs"
  - "packages/sdk/generated/agent-harness/types.gen.ts"
  - "packages/sdk/specs/agent-harness.json"
  - "postmortems/2026/2026-12-08-pr14817-judge-stalled-agent-updates-by-log-activity-make-cards-clickable-and-dismissable.md"
severity: user-facing
source: written
---

# fix(agents): judge stalled agent updates by log activity, make cards clickable and dismissable

[#14817](https://github.com/macro-inc/macro/pull/14817).

## Symptom

The coding-agent updates card on the Agents home said "No activity for 30 minutes" for a session that was actively working. The card looked clickable but did nothing, could not be dismissed, and "Chat about this" only pasted a stub into the composer.

## Root cause

The web client judged a stall from the session entity's `updatedAt`, which is `agent_session.modified_at`. Appending to `agent_session_log` never bumps that column, so every turn longer than 20 minutes looked stalled. Code-mode results also froze the server's `since`, so their stalled cards never went away.

## Fix

Stalls now come from `GET /agent-sessions/updates?kind=stalled`, which uses the newest log entry and folds no log, refreshed every two minutes while a running session is listed; a later row change outdates the report. The card header opens the session, a dismiss button hides the update across stacks and reloads (a stall's id carries its last-activity time, so a new stall shows again), and "Chat about this" fills in a complete request.

## How it was found

User report with screenshots; traced by code reading from the card's text to `selectAgentUpdates` and the columns the server bumps.

## Prevention

Unit tests in `agent-update.test.ts` and `create-agent-updates.test.ts` cover a long-running session the server does not report, a reported stall, an outdated report and dismissal.

## Prior art

None found. The card came from [#9246](https://github.com/macro-inc/macro/pull/9246), whose design judged stalls from the session list's `updatedAt`.
