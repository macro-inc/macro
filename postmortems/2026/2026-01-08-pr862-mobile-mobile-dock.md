---
pr: 862
title: "fix[mobile]: mobile dock"
date: 2026-01-08
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/component/mobile/MobileDock.tsx"
  - "js/app/packages/app/index.html"
  - "js/app/tauri/src-tauri/README.md"
  - "js/app/tauri/src-tauri/tauri.conf.json"
severity: user-facing
source: enriched
---

# fix[mobile]: mobile dock

[#862](https://github.com/macro-inc/macro/pull/862), merged 2026-01-08.

## Symptom

On mobile, a dock action could change the list filter while an open item still occupied the split.

## Root cause

`MobileDock` updated list state without ensuring that the active split contained `unified-list`.

## Fix

`MobileDock.tsx` calls `ensureUnifiedList` from the dock handlers to replace other split content before the filter changes. `index.html` uses dynamic viewport height for the app root, and `tauri.conf.json` switches the dev and build hooks to the matching `just` recipes.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
