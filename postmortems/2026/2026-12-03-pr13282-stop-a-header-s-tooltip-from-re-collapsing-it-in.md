---
pr: 13282
title: "fix(desktop): stop a header's tooltip from re-collapsing it in a loop"
date: 2026-12-03
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/signal/create-label-collapse.test.ts"
  - "apps/web/src/lib/core/signal/create-label-collapse.ts"
severity: user-facing
source: enriched
---

# fix(desktop): stop a header's tooltip from re-collapsing it in a loop

[#13282](https://github.com/macro-inc/macro/pull/13282), merged 2026-12-03.

## Symptom

In a 320-pixel Calendar header, clicking Search events could fail to open the field.

## Root cause

The header's content observer treated an empty tooltip portal node as a layout change. Remeasurement remounted the button between pointer press and release.

## Fix

Filter observer records in `create-label-collapse.ts` so empty text and comments do not trigger a layout pass. Continue measuring real element or text changes.

## How it was found

Native Linux smoke reproduction showed the Calendar button failing to open search.

## Prevention

`core/signal/create-label-collapse.test.ts` covers content-changing and non-layout mutation records.

## Prior art

None found.
