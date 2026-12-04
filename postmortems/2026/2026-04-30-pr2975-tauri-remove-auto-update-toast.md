---
pr: 2975
title: "fix[tauri]: remove auto-update toast"
date: 2026-04-30
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/component/BundleUpdateProgressBar.tsx"
severity: user-facing
source: enriched
---

# fix[tauri]: remove auto-update toast

[#2975](https://github.com/macro-inc/macro/pull/2975), merged 2026-04-30.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`BundleUpdateProgressBar.tsx` no longer watches for the transition to `Completed`. Remove the download-complete toast and its button that invoked `perform_update`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
