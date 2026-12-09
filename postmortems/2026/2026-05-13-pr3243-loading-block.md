---
pr: 3243
title: "fix(mobile): loading block"
date: 2026-05-13
area: "mobile"
crates: []
paths:
  - "js/app/packages/app/component/Launcher.tsx"
severity: user-facing
source: enriched
---

# fix(mobile): loading block

[#3243](https://github.com/macro-inc/macro/pull/3243), merged 2026-05-13.

## Symptom

Creating a block on mobile could leave the loading spinner visible indefinitely.

## Root cause

The mobile navigation interceptor consumed `openWithSplit` and returned no handle for `createBlock` to replace once creation completed.

## Fix

`Launcher.tsx` uses the loading-first flow only outside mobile. On mobile, `createBlock` waits for the new ID and opens the completed block directly.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
