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
source: backfilled
---

# fix(calendar): import Outlook series whose meetings moved

[#9915](https://github.com/macro-inc/macro/pull/9915), merged 2026-11-06.

## Symptom

_not recorded_

## Root cause

Since #9573 shipped, production Outlook calendars no longer block on one unreadable event, but the skip warning fires on recurring series: 188 of 189 skips name `instances.originalStart`. Each skipped series is missing from its calendar.

Graph leaves `originalStart` out of `GET /me/events/{id}/instances` unless the request selects it, even though its reference says it is returned for occurrences and exceptions. Macro sent no `$select`. On dev every stored occurrence of the test mailbox's Outlook series has no original start, which only happens when Graph sends none; Microsoft's Q&A threads report the same and that `$select=originalStart` brings it back. Occurrences fell back to their own start without complaint. An exception, though, cannot be paired with the slot it replaces without it, so the normalizer rejected the whole series. Any series with a moved or edited meeting in the window was skipped. The dev mailbox has no such meeting, so dev never skipped.

The same request backs `instance_at`, which finds one meeting of a series by its original start for editing, answering, deleting, ending a series at a meeting and inviting to one meeting. With no `originalStart` it matched nothing, so these were most likely broken in production for every Outlook series: an edit, answer, invitation or end of series failed as if the meeting were gone, and deleting one meeting reported success without deleting it.

The skips repeat on secondary calendars: Graph v1.0 has no delta for them, so each round lists and reads every event again, imported ones included. Primary calendars use delta and skipped each series once. A skipped series there is not read again until it changes, so a parser fix alone would not bring it back.

## Fix

- `instances` now selects `INSTANCE_PROPERTIES`: every property Graph's v1.0 `event` returns by default, plus `originalStart`. A `$select` returns only what it names, and the replacement flow copies nearly every property of an occurrence, so the list is the whole default set rather than what the normalizer reads.
- An exception Graph still returns without `originalStart` no longer hides its series. It is left out and the rest of the series imports. Precedent: Google sync never shows an exception it cannot pair with its original start (`map_upsert` and `map_snapshot` refuse it), and #9573 keeps one unreadable item from hiding what can still be shown. The two causes now report different `rejected_field` labels: `instances.originalStart.missing` for an exception without one, `instances.originalStart` for a value Macro cannot parse, which still rejects the series.
- Each event a sync step reads is stamped with the worker's `OutlookCalendarReader::READER_REVISION` (now 1) in `calendar_outlook_members.reader_revision`. A delta round also reads again the listed events that have no stored copy and were last read by an older revision, or by a build before revisions (NULL). A member it finds with a stored copy is stamped instead, so quiet polls check each member once. After this deploys, each primary calendar reads again only the series an older build skipped, once, on its next round. A skip by this build costs no further read until the event changes or the revision rises. Workers of the previous build still running during the rollout stamp nothing, so a series one of them skips is read again on a later round. Secondary calendars need nothing extra: their next round reads every event anyway.

```
before:  instances (no $select) -> exception has no originalStart -> Rejected -> series skipped, every round on secondary calendars
after:   instances ($select ... originalStart ...) -> exception pairs with its slot -> series imported
         primary calendar, next delta round: members without a copy, read by an older revision -> read again once
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
