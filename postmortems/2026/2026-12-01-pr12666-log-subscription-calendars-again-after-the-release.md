---
pr: 12666
title: "fix(calendar): log subscription calendars again after the release"
date: 2026-12-01
area: "calendar"
crates:
  - "calendar_events"
  - "macro_db_client"
paths:
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/outbound/pg/test/outlook.rs"
  - "crates/macro_db_client/migrations/20261201001618_log_subscription_calendars_after_release.sql"
severity: user-facing
source: enriched
---

# fix(calendar): log subscription calendars again after the release

[#12666](https://github.com/macro-inc/macro/pull/12666), merged 2026-12-01.

## Symptom

Cached calendars added by URL or subscribed from the web could remain without their subscription icon after release.

## Root cause

Sync entries could be consumed before every deployed instance understood the new subscription flags. A refetch through an older instance returned the old value and advanced the cache checkpoint.

## Fix

`20261201001618_log_subscription_calendars_after_release.sql` logs each visible Google URL subscription and Outlook web subscription again. Caches can refetch them after all instances serve the new metadata.

## How it was found

_not recorded_

## Prevention

`crates/calendar_events/src/outbound/pg/test/outlook.rs` adds `the_release_backfill_logs_each_visible_subscription_calendar`.

## Prior art

- [#12107](https://github.com/macro-inc/macro/pull/12107): Introduced subscription marking and the initial Google cache refresh entries.
