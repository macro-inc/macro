---
pr: 3013
title: "fix[tauri]: reduce logs"
date: 2026-05-01
area: "unknown"
crates: []
paths:
  - "js/app/packages/tauri/src/TauriProvider.tsx"
severity: user-facing
source: enriched
---

# fix[tauri]: reduce logs

[#3013](https://github.com/macro-inc/macro/pull/3013), merged 2026-05-01.

## Symptom

The native app emitted repeated bundle-update log entries while a download was in progress.

## Root cause

`TauriProvider.tsx` logged every bundle-update event without checking for repeated download status.

## Fix

Log only the first `Downloading` event in each sequence. Log other statuses and clear the flag so the next download is reported.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
