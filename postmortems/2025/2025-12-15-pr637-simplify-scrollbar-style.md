---
pr: 637
title: "fix(scrollbar): simplify scrollbar style"
date: 2025-12-15
area: "scrollbar"
crates: []
paths:
  - "js/app/packages/core/component/CustomScrollbar.tsx"
severity: user-facing
source: enriched
---

# fix(scrollbar): simplify scrollbar style

[#637](https://github.com/macro-inc/macro/pull/637), merged 2025-12-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`InnerCustomScrollbar` in `js/app/packages/core/component/CustomScrollbar.tsx` narrows the track and applies transparency through classes. It removes the velocity-dependent glow and drops box shadow from the transition properties.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
