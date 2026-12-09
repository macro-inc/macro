---
pr: 8692
title: "fix(calendar): set up the calendar view from your own inboxes only"
date: 2026-10-24
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/SetupStatus.test.tsx"
  - "apps/web/src/features/calendar-view/components/SetupStatus.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): set up the calendar view from your own inboxes only

[#8692](https://github.com/macro-inc/macro/pull/8692), merged 2026-10-24.

## Symptom

A delegated inbox could determine what the calendar setup prompt showed and which account it tried to reconnect.

## Root cause

In `SetupStatus.tsx`, setup decisions used the entire links response, including inboxes owned by other users.

## Fix

Use only the viewer's own links for setup and consent actions. Keep the prompt compact when the viewer has access to a working calendar, including a shared one.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/calendar-view/components/SetupStatus.test.tsx` checks that a delegate without an inbox of their own is asked to connect one.

## Prior art

- [#8639](https://github.com/macro-inc/macro/pull/8639): It applied the same ownership rule to the enable-calendar toast.
