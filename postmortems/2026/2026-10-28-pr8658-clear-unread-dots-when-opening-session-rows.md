---
pr: 8658
title: "fix(agent-sessions): clear unread dots when opening session rows"
date: 2026-10-28
area: "agent-sessions"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/agents-view/views/AgentsView.tsx"
  - "apps/web/src/features/block-agent/mark-session-notifications-seen.ts"
  - "apps/web/src/features/drive-view/drive-host-actions.ts"
  - "apps/web/src/features/home/components/HomeList.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view.tsx"
  - "apps/web/src/features/next-soup/soup-view/use-soup-view-hotkeys.test.ts"
  - "apps/web/src/features/next-soup/soup-view/use-soup-view-hotkeys.ts"
  - "apps/web/src/features/next-soup/utils.ts"
  - "apps/web/src/features/notifications/tests/agent-session-notification-read.test.ts"
  - "apps/web/src/features/soup/createSoupEntityActions.ts"
  - "docs/agent-guide/home.md"
severity: user-facing
source: enriched
---

# fix(agent-sessions): clear unread dots when opening session rows

[#8658](https://github.com/macro-inc/macro/pull/8658), merged 2026-10-28.

## Symptom

Opening an unread agent session from Home or the Agents sidebar left the unread dot visible.

## Root cause

The session read marker debounced an entity-level mutation without updating the row's loaded notification state.

## Fix

The row open handlers immediately mark the loaded notifications read through the notification source. `markRowNotificationsSeenOnOpen` shares the behavior across views and supports rollback if the write fails.

## How it was found

_not recorded_

## Prevention

The agent session notification tests cover immediate clearing, rollback, and retry.

## Prior art

None found.
