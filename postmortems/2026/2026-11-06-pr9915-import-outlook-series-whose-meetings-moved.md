---
pr: 9915
title: "fix(calendar): import Outlook series whose meetings moved"
date: 2026-11-06
area: "calendar"
crates:
  - "calendar_events"
  - "email_api_client"
  - "macro_db_client"
paths:
  - ".sqlx/query-af941174afa6b6693f428cc0626d9502c9875b0ed8b45ce9f64680459e6f33eb.json"
  - ".sqlx/query-c0415ed6a6b9adb805cbdc0d1e080254672d43907b79f5f23e22d3c8e47e0009.json"
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/domain/outlook.rs"
  - "crates/calendar_events/src/outbound/pg/outlook.rs"
  - "crates/calendar_events/src/outbound/pg/test/outlook.rs"
  - "crates/email_api_client/AGENTS.md"
  - "crates/email_api_client/src/outbound/outlook/calendar.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar/normalize.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar/normalize/test.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar/test.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar/test/mutations.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar/test/sync.rs"
  - "crates/macro_db_client/migrations/20261105222458_outlook_members_reader_revision.sql"
severity: user-facing
source: enriched
---

# fix(calendar): import Outlook series whose meetings moved

[#9915](https://github.com/macro-inc/macro/pull/9915), merged 2026-11-06.

## Symptom

Some recurring Outlook series disappeared from the calendar after sync skipped them for missing original occurrence times.

## Root cause

The Graph instances request did not explicitly select `originalStart`, so exceptions could not be matched and the adapter rejected the series. Primary delta sync would not revisit an unchanged skipped series.

## Fix

Select the normal instance fields plus `originalStart` and skip unreadable exceptions individually. Track Outlook reader revisions so delta sync retries previously unreadable members without stored copies.

## How it was found

Production skip telemetry overwhelmingly identified the missing instances original-start field.

## Prevention

Add Graph sync, mutation and normalization cases in `email_api_client/src/outbound/outlook/calendar` tests and revision tracking coverage in `calendar_events/src/outbound/pg/test/outlook.rs`.

## Prior art

- [#9573](https://github.com/macro-inc/macro/pull/9573): Earlier change to skip unreadable Outlook events without blocking calendar sync.
