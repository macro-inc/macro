---
pr: 9573
title: "fix(calendar): stop one unreadable Outlook event blocking calendar sync"
date: 2026-11-04
area: "calendar"
crates:
  - "calendar_events"
  - "email_api_client"
paths:
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/domain/outlook.rs"
  - "crates/calendar_events/src/outbound/pg/outlook.rs"
  - "crates/email_api_client/AGENTS.md"
  - "crates/email_api_client/src/outbound/outlook/calendar.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar/normalize.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar/recurrence.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar/test.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar/test/mutations.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar/test/sync.rs"
  - "crates/email_api_client/src/outbound/outlook/calendar/zones.rs"
severity: user-facing
source: backfilled
---

# fix(calendar): stop one unreadable Outlook event blocking calendar sync

[#9573](https://github.com/macro-inc/macro/pull/9573), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

Some Outlook calendars stopped syncing and showed "Microsoft could not synchronize this calendar" with no events. Each one was in the middle of a page of event refreshes. The first pending event failed normalization with `Microsoft returned an invalid calendar response` (a `Permanent` error), and the sync retries the first pending id until it succeeds. So that one event blocked the calendar's full scan, the calendar never reached `synced_at`, and nothing after the event was imported. The warning named neither the calendar, the event nor the field.

The event that is stuck on dev is a weekly meeting organized on Google, which Exchange imported into an Outlook calendar from the invitation. The organizer then ended the series ("this and following"). Graph gives such a meeting the range zone `tzone://Microsoft/Utc`, its own name for UTC. A sibling copy of the same series stored on dev shows that value. While the range is `noEnd`, that zone is never looked up. Once it has an `endDate`, `recurrence::from_graph` resolves it through the CLDR Windows-zone table, which does not list it, and fails. No change to the Outlook normalizer shipped when the failures started, so the onset follows these series edits, not a deploy.

## Fix

```
before:  pending [A, B, C] -> refresh A -> invalid() -> retry A forever
after:   pending [A, B, C] -> refresh A -> Unreadable { field } -> warn, retire A's copy
                           -> refresh B -> refresh C -> finish -> synced_at
```

The adapter now separates "Microsoft answered, but Macro cannot represent this event" from failures that should retry. The normalizer reports the Graph property path it rejected. `refresh_calendar_event` returns `Refreshed`, `Gone` or `Unreadable { field }`, the same split as Google sync's `SeriesOutcome { Refreshed, Gone, Malformed }`. Only an `Unreadable` result is skipped. Every other error, `Permanent` included, still retries the same id.

**What a skipped event looks like.** The precedent is Google sync, which never shows an event it cannot normalize. A skipped Outlook event is therefore absent. If it was never imported, it stays absent. If a copy was stored before, that copy is retired. Google keeps its old copy only while it blocks the whole calendar and shows the sync error. This change removes that block, so a kept copy would look current while showing a version Microsoft no longer has, such as a series' occurrences after an end the organizer added. The event's page membership is kept, so a later tombstone for it still resolves instead of forcing a full rescan.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
