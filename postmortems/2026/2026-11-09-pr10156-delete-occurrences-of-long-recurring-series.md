---
pr: 10156
title: "fix(calendar): delete occurrences of long recurring series"
date: 2026-11-09
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/calendar/graphql/mutations.ts"
  - "apps/web/src/lib/queries/calendar/graphql/range.ts"
  - "apps/web/src/lib/queries/calendar/graphql/tests/mutations.test.ts"
severity: user-facing
source: backfilled
---

# fix(calendar): delete occurrences of long recurring series

[#10156](https://github.com/macro-inc/macro/pull/10156), merged 2026-11-09.

## Symptom

_not recorded_

## Root cause

Deleting an occurrence of a recurring event could fail with the toast
"Failed to delete event: record selection accepts at most 500 keys". No
request was sent to the server.

Macro task: https://macro.com/app/task/01a1c181-c8fb-76ce-8b63-82778c350358

Before sending a delete, RSVP, update or invite, the GraphQL calendar
mutations read every cached occurrence of the event in a single
`readRecordsByKeys` call (`cachedOccurrences`). The cache hosts reject any
selection over `MAX_RECORD_SELECTION_PAGE_SIZE` (500) keys.

The server materializes a series from one year back to two years ahead. Delta
sync and mutation answers carry the event's full occurrence set, so once one of
them has reached a device, a daily series (about 1,096 occurrences) or a
weekday series (about 783) is over the limit there. Other devices hold only the
weeks they have viewed, which is why the failure was hard to reproduce. In
Datadog, the failed `calendar.delete_event` spans took about 50 ms, had no
network child, and had no matching `DeleteCalendarEvent` on the server.

## Fix

- `range.ts`: new `readOccurrenceRecords`, which reads occurrence records one
  selection page at a time. `readOccurrenceItems` already paged and now uses
  it.
- `mutations.ts`: `cachedOccurrences` reads through `readOccurrenceRecords`, so
  delete, RSVP, update and invite all handle large series. The 500-key limit
  and the delete semantics are unchanged.
- `mutations.test.ts`: the fake cache host now enforces
  `validateRecordSelectionKeys` the way the real hosts do. A new regression
  test deletes one occurrence, past the first page, of a 600-occurrence series.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/calendar/graphql/tests/mutations.test.ts`

## Prior art

_not recorded_
