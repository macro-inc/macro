---
pr: 2393
title: "fix: file type change update quick access provider name"
date: 2026-04-06
area: "repo"
crates: []
paths:
  - "js/app/packages/core/context/quickAccess/QuickAccessProvider.tsx"
severity: user-facing
source: backfilled
---

# fix: file type change update quick access provider name

[#2393](https://github.com/macro-inc/macro/pull/2393), merged 2026-04-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

we need to use raw name instead of item.name since item.name might already contain the extension which would cause doubling

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
