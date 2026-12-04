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
source: enriched
---

# fix(search): index property changes on calendar events

[#11431](https://github.com/macro-inc/macro/pull/11431), merged 2026-11-19.

## Symptom

Calendar search could return old event properties after an edit until the event was fully indexed again.

## Root cause

`process_entity_property_update` fell through to the unindexed-type arm for `EntityType::CalendarEvent`.

## Fix

`properties.rs` calls `update_calendar_event_properties` for calendar events. It names unindexed entity types explicitly so the compiler flags a newly added type.

## How it was found

_not recorded_

## Prevention

`services/search_processing_service/src/process/properties/test.rs` checks the calendar event index update request.

## Prior art

None found.
