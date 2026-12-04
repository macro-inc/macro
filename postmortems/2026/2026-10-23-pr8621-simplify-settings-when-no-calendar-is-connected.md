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
source: enriched
---

# fix(calendar): simplify settings when no calendar is connected

[#8621](https://github.com/macro-inc/macro/pull/8621), merged 2026-10-23.

## Symptom

With one linked Google account awaiting calendar permission, Settings showed two connection actions and sections about calendars that did not exist.

## Root cause

`ConnectedCalendars` rendered both the account list and a general connection action, and `TeamSharingSettings` rendered the busy calendar section without entries.

## Fix

The single pending account gets one Connect calendar action. The visibility note requires a connected calendar, and the busy calendar section requires data, loading, or error state.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
