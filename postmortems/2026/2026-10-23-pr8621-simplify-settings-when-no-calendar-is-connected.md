---
pr: 8621
title: "fix(calendar): simplify settings when no calendar is connected"
date: 2026-10-23
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-team/components/team-sharing-settings.tsx"
  - "apps/web/src/features/calendar/components/connected-calendars.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): simplify settings when no calendar is connected

[#8621](https://github.com/macro-inc/macro/pull/8621), merged 2026-10-23.

## Symptom

_not recorded_

## Root cause

With one Google account that hasn't granted calendar permission, Settings → Calendar showed a "Connect account" button, an account row with its own "Connect calendar" button, a visibility/colors note about calendars that don't exist yet, and an empty "Calendars that count as busy" section.

## Fix

- When the only linked account needs calendar permission, the Google Calendar row shows a single "Connect calendar" action for that account, with no account list.
- The "Visibility and colors are saved in this browser" note appears only once some calendar is connected.
- "Calendars that count as busy" is hidden when there are no calendars to list (still shown while loading or on error).
- Multi-account layouts are unchanged.
- Updated `docs/agent-guide/calendar.md`.

[Single pending account (top) and multi-account (bottom)](https://cursor.com/agents/bc-3a11ea1d-473a-425a-8417-568d3ce4a545/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fcalendar-not-connected.png)

<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-3a11ea1d-473a-425a-8417-568d3ce4a545?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-3a11ea1d-473a-425a-8417-568d3ce4a545&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
