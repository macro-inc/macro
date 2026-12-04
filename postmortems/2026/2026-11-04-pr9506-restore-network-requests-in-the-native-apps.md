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
source: backfilled
---

# fix(tauri): restore network requests in the native apps

[#9506](https://github.com/macro-inc/macro/pull/9506), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

Since the latest over-the-air web bundle, the iOS and Android apps fail
every API request and stop at "Unable to connect. Please check your
network." The desktop Tauri app runs the same entry code.

#9302 changed `platformFetch` to call `globalThis.fetch`, expecting startup
to install the native transport through `initializePlatformFetch`. Nothing
calls it. The entry point's Tauri override in `index.tsx` still forwarded
every non-localhost request to `platformFetch`, which reads the global back,
so each request re-entered the override until it threw
`RangeError: Maximum call stack size exceeded`. The identity check then
failed with a non-401 error, and the app showed the session-verification
fallback. Telemetry goes through the same fetch, so the new bundle reports
no spans or logs from mobile; web is unaffected because the override is
Tauri-only.

## Fix

```
before: window.fetch (override) ─► platformFetch ─► globalThis.fetch (override) ─► …
after:  window.fetch (override) ─► createPlatformFetch(webview fetch) ─► plugin-http / webview
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/util/platformFetch.test.ts`

## Prior art

_not recorded_
