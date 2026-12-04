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
source: backfilled
---

# fix(core): attach custom origin to sync service requests when in tauri

[#873](https://github.com/macro-inc/macro/pull/873), merged 2026-01-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Cloudflare has some kind of waf rule that blocks requests coming from tauri hostname.
Seems like the only simple way to fix this is to manually set the origin.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
