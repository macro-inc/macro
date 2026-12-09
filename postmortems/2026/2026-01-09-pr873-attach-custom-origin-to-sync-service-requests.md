---
pr: 873
title: "fix(core): attach custom origin to sync service requests when in tauri"
date: 2026-01-09
area: "core"
crates: []
paths:
  - "js/app/packages/service-clients/service-sync/client.ts"
  - "js/app/tauri/src-tauri/Cargo.toml"
severity: user-facing
source: enriched
---

# fix(core): attach custom origin to sync service requests when in tauri

[#873](https://github.com/macro-inc/macro/pull/873), merged 2026-01-09.

## Symptom

Sync service requests from the desktop app were blocked at the edge.

## Root cause

The default Tauri request origin used the desktop hostname, which the edge rejected.

## Fix

Update `syncFetch` in `service-sync/client.ts` to send the corresponding web app origin for Tauri requests. Enable header configuration support in the desktop HTTP plugin dependency.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
