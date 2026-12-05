---
pr: 10499
title: "fix(calls): fetch background effect assets through the desktop webview"
date: 2026-11-12
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/util/platformFetch.test.ts"
  - "apps/web/src/lib/core/util/platformFetch.ts"
severity: user-facing
source: enriched
---

# fix(calls): fetch background effect assets through the desktop webview

[#10499](https://github.com/macro-inc/macro/pull/10499), merged 2026-11-12.

## Symptom

Call blur and image backgrounds could fail to activate in the desktop app.

## Root cause

Native HTTP scope excluded the hosts serving the MediaPipe WASM and segmentation model, preventing the background processor from starting.

## Fix

`platformFetch.ts` routes requests to those asset hosts through the webview. This allows the processor to load its cross-origin dependencies.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/util/platformFetch.test.ts` checks that both asset requests use webview fetch.

## Prior art

- [#9506](https://github.com/macro-inc/macro/pull/9506): previously changed network transport routing in the native app.
