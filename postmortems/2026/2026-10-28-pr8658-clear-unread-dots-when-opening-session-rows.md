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
source: backfilled
---

# fix(agent-sessions): clear unread dots when opening session rows

[#8658](https://github.com/macro-inc/macro/pull/8658), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

Opening an agent session from Home (or the Agents sidebar) left its blue unread dot in place. The session's `AgentSessionReadMarker` only marks the entity after a 2s debounce, through an entity-wide mutation that never touches the notifications attached to the list row, which is what the dot reads. Calendar rows had the same gap, fixed in #8528.

## Fix

- Add `markAgentSessionNotificationsSeenOnOpen`, mirroring the calendar helper: on row open, pass the row's loaded unread notifications through `notificationSource.bulkMarkAsRead`, so the dot clears immediately and comes back if the write fails. Rows with no loaded notifications send nothing; the opened session's marker still covers them.
- Replace the calendar-only export with `markRowNotificationsSeenOnOpen` (calendar events and agent sessions), used by Home, Soup, hotkeys, entity actions, and Drive open paths.
- Mark rows opened from the Agents view sidebar too.
- Tests for immediate clear, rollback on failure, and retry; updated the web `AGENTS.md` entry and the Home agent guide.


<div><a href="https://cursor.com/agents/bc-0e3601af-601f-4a70-a9b1-1a102ada4c76?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-0e3601af-601f-4a70-a9b1-1a102ada4c76&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/soup-view/use-soup-view-hotkeys.test.ts`
- `apps/web/src/features/notifications/tests/agent-session-notification-read.test.ts`

## Prior art

_not recorded_
