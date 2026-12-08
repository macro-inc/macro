---
pr: 2712
title: "fix[tauri]: sync service"
date: 2026-04-21
area: "unknown"
crates: []
paths:
  - "js/app/tauri/src-tauri/src/lib.rs"
severity: user-facing
source: enriched
---

# fix[tauri]: sync service

[#2712](https://github.com/macro-inc/macro/pull/2712), merged 2026-04-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

In Tauri's `merge_header_callback`, set the Origin header for requests to the sync worker. Use the development or production app origin according to the build.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
