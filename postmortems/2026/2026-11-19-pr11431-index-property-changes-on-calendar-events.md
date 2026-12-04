---
pr: 11431
title: "fix(search): index property changes on calendar events"
date: 2026-11-19
area: "search"
crates:
  - "search_processing_service"
paths:
  - "services/search_processing_service/src/process/properties.rs"
  - "services/search_processing_service/src/process/properties/test.rs"
severity: user-facing
source: backfilled
---

# fix(search): index property changes on calendar events

[#11431](https://github.com/macro-inc/macro/pull/11431), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The property handler had no arm for calendar events, so a property change on one was logged as an unindexed type and its search document kept the old properties until the event was next indexed in full. Calendar events now go to the calendar event index's properties update, as the other indexed types do, and the types without a properties index are named instead of caught by a wildcard, so a new indexed type fails to compile rather than being skipped. Documents that are already stale are repaired by `POST /internal/backfill/calendar-events`, which re-reads each event's properties.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
