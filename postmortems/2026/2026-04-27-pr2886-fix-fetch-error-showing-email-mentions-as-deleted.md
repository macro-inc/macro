---
pr: 2886
title: "fix(mentions): fix fetch error showing email mentions as deleted"
date: 2026-04-27
area: "mentions"
crates: []
paths:
  - "js/app/packages/core/component/Properties/component/panel/PropertyLabel.tsx"
  - "js/app/packages/queries/preview/fetchers.ts"
  - "js/app/packages/queries/preview/preview.ts"
severity: user-facing
source: enriched
---

# fix(mentions): fix fetch error showing email mentions as deleted

[#2886](https://github.com/macro-inc/macro/pull/2886), merged 2026-04-27.

## Symptom

An email mention could display as deleted after a preview fetch error.

## Root cause

`fetchPreviewBatch` destructured six request results into five slots, which left the email response out of the result map.

## Fix

`queries/preview/fetchers.ts` flattens all batch responses before indexing them and selects fetchers by explicit entity type. `preview.ts` also confines simulated delays and failures to `LOCAL_ONLY`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
