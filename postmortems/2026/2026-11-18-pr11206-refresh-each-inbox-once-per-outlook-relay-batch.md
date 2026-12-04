---
pr: 11206
title: "fix(calendar): refresh each inbox once per Outlook relay batch"
date: 2026-11-18
area: "calendar"
crates:
  - "calendar_events"
  - "calendar_service"
paths:
  - ".sqlx/query-95ee46b63e63ae4e37f910c12e2828d39b52ee77d480a2d92d873a1b4912bc21.json"
  - "crates/calendar_events/src/domain/outlook.rs"
  - "crates/calendar_events/src/domain/outlook/test.rs"
  - "crates/calendar_events/src/outbound/pg/outlook.rs"
  - "crates/calendar_events/src/outbound/pg/test/outlook.rs"
  - "services/calendar_service/AGENTS.md"
severity: user-facing
source: enriched
---

# fix(calendar): refresh each inbox once per Outlook relay batch

[#11206](https://github.com/macro-inc/macro/pull/11206), merged 2026-11-18.

## Symptom

An Outlook calendar import or bulk change could send a refresh for every event revision,
repeatedly refetching clients' calendars.

## Root cause

The projection relay claimed one due row, published it, and refreshed clients before
claiming the next one.

## Fix

`crates/calendar_events/src/domain/outlook.rs` claims up to 100 revisions and publishes
them before refreshing each affected inbox once. `outbound/pg/outlook.rs` supports the
batch claim, and a partial round waits for the existing poll interval.

## How it was found

Turning one Outlook calendar off and on in development produced 126 refreshes in about
50 seconds.

## Prevention

`crates/calendar_events/src/domain/outlook/test.rs` covers the batch relay, and
`outbound/pg/test/outlook.rs` updates claim coverage.

## Prior art

None found.
