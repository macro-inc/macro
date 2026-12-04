---
pr: 9506
title: "fix(tauri): restore network requests in the native apps"
date: 2026-11-04
area: "tauri"
crates:
  - "web"
paths:
  - "apps/web/src/index.tsx"
  - "apps/web/src/lib/core/util/platformFetch.test.ts"
  - "apps/web/src/lib/core/util/platformFetch.ts"
severity: user-facing
source: enriched
---

# fix(tauri): restore network requests in the native apps

[#9506](https://github.com/macro-inc/macro/pull/9506), merged 2026-11-04.

## Symptom

After an over-the-air bundle update, the native apps could fail every API request and show Unable to connect.

## Root cause

`index.tsx` overrode global fetch to call `platformFetch`, but `platformFetch` called the same global fetch again. Each request recursed until stack overflow.

## Fix

`installPlatformFetch` captures the original webview fetch before installing the proxy. It routes native requests through the plugin and keeps the original fetch for designated browser requests.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/util/platformFetch.test.ts` exercises the installed global override and verifies requests reach both transports without recursion.

## Prior art

- [#9302](https://github.com/macro-inc/macro/pull/9302): Changed `platformFetch` to delegate through global fetch.
