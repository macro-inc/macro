---
pr: 1161
title: "fix: include inter italic"
date: 2026-01-23
area: "repo"
crates: []
paths:
  - "js/app/packages/app/index.html"
severity: user-facing
source: enriched
---

# fix: include inter italic

[#1161](https://github.com/macro-inc/macro/pull/1161), merged 2026-01-23.

## Symptom

The app's font request did not provide an italic Inter face.

## Root cause

`index.html` requested only the weight axis for Inter.

## Fix

`index.html` requests both upright and italic variants. Both use the existing 100–900 weight range.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
