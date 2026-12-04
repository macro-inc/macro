---
pr: 8635
title: "fix(calendar): stop offering Add to calendar once you have asked to join"
date: 2026-10-23
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/SharedEventActions.test.tsx"
  - "apps/web/src/features/calendar-view/components/SharedEventActions.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): stop offering Add to calendar once you have asked to join

[#8635](https://github.com/macro-inc/macro/pull/8635), merged 2026-10-23.

## Symptom

_not recorded_

## Root cause

A member who asked to join a channel-shared event could still press Add to calendar while the request was open. If the sharer then accepted, Google folded the invitation into the snapshot Add to calendar had imported (they share the meeting's iCalendar UID), and Macro kept treating the copy as a snapshot: no RSVP, and a note that it does not update. Seen on dev with a throwaway event, and it is the state a real request on dev is in now.

## Fix

- `SharedEventActions` hides Add to calendar while the viewer's request is pending, just sent, or accepted, and offers it again after a decline. Download .ics stays. The card is shared by the desktop hover card and the phone bottom sheet.
- Accepted is included on purpose: until the invitation syncs, the mention still shows the card, and a snapshot added in that window would fold in the same way.
- The calendar agent guide describes the rule.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/calendar-view/components/SharedEventActions.test.tsx`

## Prior art

_not recorded_
