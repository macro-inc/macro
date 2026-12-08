---
pr: 9597
title: "fix(tauri): route native fetches by service and origin, not by name"
date: 2026-11-04
area: "tauri"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/util/platformFetch.test.ts"
  - "apps/web/src/lib/core/util/platformFetch.ts"
severity: user-facing
source: enriched
---

# fix(tauri): route native fetches by service and origin, not by name

[#9597](https://github.com/macro-inc/macro/pull/9597), merged 2026-11-04.

## Symptom

Tauri service requests on loopback skipped the native cookie jar, and unrelated remote URLs with “localhost” could take the wrong transport.

## Root cause

The global fetch proxy in `platformFetch.ts` short-circuited any URL containing that substring before transport selection.

## Fix

Route all requests through `createPlatformFetch`, which matches the exact local IPC and asset endpoints for webview routing. Forward a Request's abort signal when no init signal is supplied.

## How it was found

_not recorded_

## Prevention

Add global proxy tests for service, asset, and remote URLs and cancellation in `lib/core/util/platformFetch.test.ts`.

## Prior art

- [#9506](https://github.com/macro-inc/macro/pull/9506): Earlier fix to native app request routing in the same fetch implementation.
