---
pr: 3720
title: "fix(icon): refine animated company icon"
date: 2026-06-02
area: "icon"
crates: []
paths:
  - "js/app/packages/icon/wide-company.tsx"
severity: user-facing
source: enriched
---

# fix(icon): refine animated company icon

[#3720](https://github.com/macro-inc/macro/pull/3720), merged 2026-06-02.

## Symptom

The animated company icon's buildings grew around a point above their bases.

## Root cause

The building transforms in `icon/wide-company.tsx` used origins above the bottom points.

## Fix

The animation now anchors each building at its lower point so scaling grows upward. It also adjusts the translation for both buildings.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
