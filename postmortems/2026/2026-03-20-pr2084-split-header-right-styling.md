---
pr: 2084
title: "fix: split header right styling"
date: 2026-03-20
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/split-layout/components/SplitHeader.tsx"
severity: user-facing
source: enriched
---

# fix: split header right styling

[#2084](https://github.com/macro-inc/macro/pull/2084), merged 2026-03-20.

## Symptom

The right side of the split header left a 2px gap when the spotlight and list navigation
controls were hidden.

## Root cause

`SplitHeader` kept an empty flex group in the layout when the two controls were hidden.

## Fix

`js/app/packages/app/component/split-layout/components/SplitHeader.tsx` uses
`shouldShowRightmost` for both the rightmost group's visibility and the adjacent group's
padding. The conditional group sits outside the portal mount.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2082](https://github.com/macro-inc/macro/pull/2082): Fixes the crash caused by placing `Show` directly inside this portal mount.
