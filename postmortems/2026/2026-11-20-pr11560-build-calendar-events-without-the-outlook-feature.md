---
pr: 11560
title: "fix(calendar): build calendar_events without the outlook feature"
date: 2026-11-20
area: "calendar"
crates:
  - "calendar_events"
paths:
  - "crates/calendar_events/src/outbound/pg.rs"
severity: user-facing
source: backfilled
---

# fix(calendar): build calendar_events without the outlook feature

[#11560](https://github.com/macro-inc/macro/pull/11560), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

#11523 added two `UpsertedCalendar` fields that only the Outlook discovery reads, so a build of `calendar_events` with `postgres` and without `outlook` failed on dead code under `-D warnings`. That broke the Cloud Storage check, test and build-service-bins jobs on every PR. Both fields and their initializers now exist only with the `outlook` feature.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
