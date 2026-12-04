---
pr: 11237
title: "fix(calendar): undo a booking move the host's calendar refuses"
date: 2026-11-18
area: "calendar"
crates:
  - "calendar_scheduling"
paths:
  - ".sqlx/query-51460044bcd559f7bd4f736786de74681260ed36429b886cdfb14215cf2a28ed.json"
  - ".sqlx/query-dd0c184d2f11e6e7886970c545ae6e712d36c17d1b4ae86c7d421d8e1151dd3d.json"
  - "crates/calendar_scheduling/README.md"
  - "crates/calendar_scheduling/src/domain/recovery.rs"
  - "crates/calendar_scheduling/src/domain/service/test.rs"
  - "crates/calendar_scheduling/src/outbound/administration_client.rs"
  - "crates/calendar_scheduling/src/outbound/administration_client/test.rs"
  - "crates/calendar_scheduling/src/outbound/postgres.rs"
  - "crates/calendar_scheduling/src/outbound/postgres/test.rs"
  - "docs/design/calendar-scheduling-v1.md"
severity: user-facing
source: enriched
---

# fix(calendar): undo a booking move the host's calendar refuses

[#11237](https://github.com/macro-inc/macro/pull/11237), merged 2026-11-18.

## Symptom

If a host calendar refused a booking move, the booking could show the requested time despite the unchanged event and continue to reserve both times.

## Root cause

The recovery handler abandoned a refused move without compensating for the booking and reservation changes made before the calendar write.

## Fix

`calendar_scheduling/src/domain/recovery.rs` rolls back a move refused on its first attempt, restoring the prior time and releasing the new reservation. Later refusals keep the existing recovery behavior when an earlier outcome is unknown.

## How it was found

_not recorded_

## Prevention

`crates/calendar_scheduling/src/domain/service/test.rs` and `outbound/postgres/test.rs` cover calendar refusal and booking rollback.

## Prior art

- [#11207](https://github.com/macro-inc/macro/pull/11207): addressed retry behavior when the host calendar refused a booking.
