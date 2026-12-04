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
source: backfilled
---

# fix(calls): fetch background effect assets through the desktop webview

[#10499](https://github.com/macro-inc/macro/pull/10499), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

In the desktop app, call background blur and image backgrounds never turned on. The app routes cross-origin `fetch` calls through the native HTTP client, and that client's scope does not allow jsDelivr or Google Cloud Storage. `@livekit/track-processors` loads MediaPipe's WASM and its segmentation model from those two hosts, so the processor failed to start and the selection quietly reverted.

## Fix

- Send `cdn.jsdelivr.net` and `storage.googleapis.com` requests through the webview's fetch, like other third-party hosts that allow any origin.
- Add tests that the MediaPipe asset URLs stay on the webview transport.

MACRO-01a1d0d3-9f1f-7cef-b674-35fcf0727895

Macro agent session: https://macro.com/app/agent/b82f6f59-9415-5c68-bac3-3497b5bb1bf7

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/util/platformFetch.test.ts`

## Prior art

_not recorded_
