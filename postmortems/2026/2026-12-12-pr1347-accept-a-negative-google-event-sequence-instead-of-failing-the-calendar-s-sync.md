---
pr: 1347
title: "fix(calendar): accept a negative Google event sequence instead of failing the calendar's sync"
date: 2026-12-12
area: "calendar"
crates:
  - "calendar_events_outbound"
paths:
  - "crates/calendar/calendar_events/outbound/src/google.rs"
  - "crates/calendar/calendar_events/outbound/src/google/test.rs"
  - "postmortems/2026/2026-12-12-pr1347-accept-a-negative-google-event-sequence-instead-of-failing-the-calendar-s-sync.md"
severity: user-facing
source: written
---

# fix(calendar): accept a negative Google event sequence instead of failing the calendar's sync

[#1347](https://github.com/macro-inc/macro-internal/pull/1347).

## Symptom

A connected Google calendar stopped syncing. calendar-service logged
`invalid value: integer -1125232019, expected u32` on every sync attempt,
about 46 times every 4 hours for at least 5 days.

## Root cause

`GoogleEvent.sequence` was `Option<u32>`. Google returns `sequence` as a signed
integer, and an event imported from another calendar keeps that calendar's
iCalendar SEQUENCE, which can be negative. One such event failed the decode of
its whole listing page.

## Fix

Decode `sequence` as `i64`. Map it to Macro's `u32` revision by turning
negative values into 0 and values above `u32::MAX` into `u32::MAX`. Keep
Google's value in the raw payload.

## How it was found

The calendar-service error-log anomaly alert. Grouping its error logs by
message showed this decode error steady from a single calendar.

## Prevention

A unit test decodes a listing with negative and oversized sequences.

## Prior art

None found.
