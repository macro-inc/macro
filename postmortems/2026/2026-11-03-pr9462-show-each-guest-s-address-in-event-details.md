---
pr: 9462
title: "fix(calendar): show each guest's address in event details"
date: 2026-11-03
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar/components/EventDetails.test.tsx"
  - "apps/web/src/features/calendar/components/EventDetails.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): show each guest's address in event details

[#9462](https://github.com/macro-inc/macro/pull/9462), merged 2026-11-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Event details listed guests and the organizer by name only, so a guest from outside the team had no address to tell who they are or to reach them. Each guest row and the organizer row now show the address on a muted line under the name, as the user card does, show it once when the name already is the address, and wrap it instead of truncating in a narrow popover or on a phone. The rows still come only from the guests the viewer's copy holds, so a hidden guest list, a channel share's hover card and teammates' read-only details expose nothing new.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar/components/EventDetails.test.tsx`

## Prior art

_not recorded_
