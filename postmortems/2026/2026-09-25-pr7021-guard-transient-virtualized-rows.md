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
source: backfilled
---

# fix(reviews): guard transient virtualized rows

[#7021](https://github.com/macro-inc/macro/pull/7021), merged 2026-09-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Guard Reviews virtualizer output with `<Show>` when a changing list briefly exposes an out-of-range item.
- Prevent undefined entities from reaching `ListEntity` and crashing the Reviews page.

The deployed stack source map points to `isChannelEntity(props.entity)` in the shared wide list layout. The virtualizer can temporarily index past the end of its updated data during a range change.

## How it was found

_not recorded_

## Prevention

- Biome formatting and `git diff --check` passed.
- Tests and browser checks were skipped per request.

## Prior art

_not recorded_
