---
pr: 7021
title: "fix(reviews): guard transient virtualized rows"
date: 2026-09-25
area: "reviews"
crates:
  - "web"
paths:
  - "apps/web/src/features/reviews-view/components/ReviewsList.tsx"
severity: user-facing
source: enriched
---

# fix(reviews): guard transient virtualized rows

[#7021](https://github.com/macro-inc/macro/pull/7021), merged 2026-09-25.

## Symptom

The Reviews page could crash when its virtualized list shrank.

## Root cause

`ReviewsList.tsx` could briefly receive a stale virtualizer index and pass an undefined entity to `ListEntity`.

## Fix

The virtualized row wraps its item in `Show`. It renders `ReviewRow` only after verifying the item exists.

## How it was found

The deployed stack source map pointed to `isChannelEntity(props.entity)` in the shared row layout.

## Prevention

No new regression test added.

## Prior art

None found.
