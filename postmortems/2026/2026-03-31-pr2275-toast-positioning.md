---
pr: 2275
title: "fix: toast positioning"
date: 2026-03-31
area: "repo"
crates: []
paths:
  - "js/app/packages/core/component/Toast/Toast.tsx"
  - "js/app/packages/core/component/Toast/ToastRegion.tsx"
severity: user-facing
source: enriched
---

# fix: toast positioning

[#2275](https://github.com/macro-inc/macro/pull/2275), merged 2026-03-31.

## Symptom

_not recorded_

## Root cause

`ToastRegion` set the list width and placed the mobile region 80 pixels from the bottom.

## Fix

`Toast.tsx` puts the 90-viewport-width-percent sizing on individual toast content. `ToastRegion.tsx` drops the list width utilities and raises the mobile region to a 94-pixel bottom offset.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2247](https://github.com/macro-inc/macro/pull/2247): Adjusted mobile toast sizing in the same components.
