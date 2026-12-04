---
pr: 5736
title: "fix(calendar): aim deep links at the event in the URL query"
date: 2026-08-19
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-calendar/CalendarBlockAdapter.tsx"
severity: user-facing
source: enriched
---

# fix(calendar): aim deep links at the event in the URL query

[#5736](https://github.com/macro-inc/macro/pull/5736), merged 2026-08-19.

## Symptom

Opening a copied calendar event URL displayed the calendar without selecting the event.

## Root cause

`CalendarBlockAdapter` derived its target from split content props, which did not receive the URL query string.

## Fix

Read `eventId` and `occurrenceKey` as the initial target for single-split links. When the range is absent, resolve the event through the mention preview API.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
