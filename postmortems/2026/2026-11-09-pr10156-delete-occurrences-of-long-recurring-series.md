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
source: enriched
---

# fix(calendar): delete occurrences of long recurring series

[#10156](https://github.com/macro-inc/macro/pull/10156), merged 2026-11-09.

## Symptom

Deleting an occurrence in a long recurring series could fail before sending the request, with `record selection accepts at most 500 keys`.

## Root cause

`cachedOccurrences` in `calendar/graphql/mutations.ts` read all occurrence records through a single cache selection, which caps each request at 500 keys.

## Fix

`range.ts` adds `readOccurrenceRecords` to read keys in selection-sized pages. Mutation and range readers use that helper so an entire series can be hydrated.

## How it was found

Failed delete spans had no network child and no corresponding server request.

## Prevention

`apps/web/src/lib/queries/calendar/graphql/tests/mutations.test.ts` exercises mutation preparation with more occurrence keys than a single selection accepts.

## Prior art

None found.
