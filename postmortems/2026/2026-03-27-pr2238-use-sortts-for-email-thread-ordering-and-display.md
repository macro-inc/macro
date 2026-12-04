---
pr: 2238
title: "fix(soup): use sortTs for email thread ordering and display"
date: 2026-03-27
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/sort-options.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/entity/src/extractors/entity-timestamp.tsx"
  - "js/app/packages/entity/src/types/entity.ts"
  - "js/app/packages/queries/soup/transform-utils.ts"
severity: user-facing
source: backfilled
---

# fix(soup): use sortTs for email thread ordering and display

[#2238](https://github.com/macro-inc/macro/pull/2238), merged 2026-03-27.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Email threads in soup were displaying updatedAt as the timestamp and being client-side sorted by updatedAt/createdAt/viewedAt, which does not match the backend actual sort order (effective_ts / sortTs). This caused emails to appear in the wrong order and show incorrect timestamps.

- Add sortTs to EntityBase and map it from the soup API response for email threads
- Use sortTs as the preferred timestamp in EntityTimestamp and SoupViewList for emails
- Update client-side sort comparators (sortByUpdatedAt, sortByCreatedAt, sortByViewedAt) to prefer sortTs when present
- Non-email entities are unaffected — they do not have sortTs and retain existing behavior

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
