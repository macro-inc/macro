---
pr: 11244
title: "fix(calendar): refresh Outlook viewers when a sync error badge changes"
date: 2026-11-18
area: "calendar"
crates:
  - "calendar_events"
  - "email_api_client"
paths:
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/domain/outlook.rs"
  - "crates/calendar_events/src/outbound/pg/outlook.rs"
  - "crates/calendar_events/src/outbound/pg/test/outlook.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar/test/sync.rs"
severity: user-facing
source: enriched
---

# fix(calendar): refresh Outlook viewers when a sync error badge changes

[#11244](https://github.com/macro-inc/macro/pull/11244), merged 2026-11-18.

## Symptom

An Outlook calendar's sync error badge could appear or clear only on the next poll or reload.

## Root cause

The badge write and change log did not trigger a viewer refresh for either transition.

## Fix

Return badge visibility changes from `fail_outlook_calendar` and report cleared badges with the round checkpoint. Have `OutlookCalendarSync::run_once` refresh viewers on those changes.

## How it was found

_not recorded_

## Prevention

Cover badge transitions in `crates/calendar_events/src/outbound/pg/test/outlook.rs` and `crates/email_api_client/src/outbound/outlook/calendar/test/sync.rs`.

## Prior art

None found.
