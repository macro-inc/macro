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
source: enriched
---

# fix(calendar): stop offering Add to calendar once you have asked to join

[#8635](https://github.com/macro-inc/macro/pull/8635), merged 2026-10-23.

## Symptom

A user could import a channel-shared event while waiting to join it. A later invitation could merge into that snapshot and still offer no RSVP.

## Root cause

`SharedEventActions` did not consistently hide the import action during a join request. The snapshot and invitation shared an iCalendar UID.

## Fix

Hide Add to calendar while the request is pending, just sent, or accepted. Restore it if the request is declined and retain the download action.

## How it was found

_not recorded_

## Prevention

`calendar-view/components/SharedEventActions.test.tsx` checks the action across pending, accepted, and declined states.

## Prior art

- [#8607](https://github.com/macro-inc/macro/pull/8607): Implemented provider-compatible snapshots for the shared event import.
