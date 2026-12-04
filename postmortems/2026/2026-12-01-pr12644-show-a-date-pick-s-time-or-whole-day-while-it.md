---
pr: 12644
title: "fix(tasks): show a date pick's time or whole day while it saves"
date: 2026-12-01
area: "tasks"
crates:
  - "web"
paths:
  - "apps/web/src/features/property/core/Root.test.tsx"
  - "apps/web/src/features/property/utils/transforms.ts"
severity: user-facing
source: enriched
---

# fix(tasks): show a date pick's time or whole day while it saves

[#12644](https://github.com/macro-inc/macro/pull/12644), merged 2026-12-01.

## Symptom

While a date property saved, removing its time could display midnight and adding a time could still display only the day.

## Root cause

In `withApiValues`, the optimistic rendering merged the picked value while retaining the old `hasTime` flag.

## Fix

Use the selected `hasTime` in `apps/web/src/features/property/utils/transforms.ts` and omit it for a whole day. The pill shows the picked representation during the save.

## How it was found

_not recorded_

## Prevention

Hold the save and test both directions in `apps/web/src/features/property/core/Root.test.tsx`.

## Prior art

- [#9124](https://github.com/macro-inc/macro/pull/9124): introduced the picked-value display while a save runs.
