---
pr: 8213
title: "fix(observability): symbolicate web and native errors and drop browser noise"
date: 2026-10-19
area: "observability"
crates:
  - "web"
paths:
  - ".agents/rules/web/startup-bundle.md"
  - "apps/web/docs/ios-releases.md"
  - "apps/web/scripts/ios-build.sh"
  - "apps/web/scripts/ios-native-env.sh"
  - "apps/web/scripts/ios-release.sh"
  - "apps/web/src/lib/analytics/analytics.test.ts"
  - "apps/web/src/lib/analytics/analytics.ts"
  - "apps/web/src/lib/analytics/exceptionList.ts"
  - "apps/web/src/lib/core/util/ignorableErrors.ts"
  - "apps/web/src/observability/browser.test.ts"
  - "apps/web/src/observability/browser.ts"
  - "apps/web/vite.base.ts"
severity: user-facing
source: backfilled
---

# fix(observability): symbolicate web and native errors and drop browser noise

[#8213](https://github.com/macro-inc/macro/pull/8213), merged 2026-10-19.

## Symptom

_not recorded_

## Root cause

PostHog can't symbolicate most Macro errors, and Datadog is missing whole platforms:

- **Web source map is too large.** The entry chunk's map is 44 MB. PostHog refuses maps over 25,000,000 bytes (`Response from https://macro.com/app/app-gifhAVYj.js.map exceeded the 25000000 byte limit`). Frames in that chunk stay minified, and each deploy files the same bugs under new issue IDs.
- **Native frames can't be fetched.** iOS, Android and desktop frames point at `tauri://localhost/app/...` or `https://tauri.localhost/app/...`. PostHog reports "This frame had no source url or chunk id" for them.
- **Noise filters miss.** The `ResizeObserver` filter used exact matching and missed the trailing period browsers add: 13k events from 405 users in three days. Extension errors, such as the `M_ID` failure from extension `eppiocemhmnlbhjplcgkofciiegomcon` (5,031 Datadog logs), reached both PostHog and Datadog.
- **iOS sends nothing to Datadog.** The App Store workflow embeds only the PostHog key, so the iOS bundle has no OTLP exporter.

Desktop's missing exporter in the Nix build is handled separately by the Nix build parity work; this PR does not touch `nix/tauri-desktop.nix`.

## Fix

```
before: app-[hash].js                       map 43.8 MB  (rejected by PostHog)
after:  app-[hash].js         4.2 MB code   map 17.9 MB
        vendor-[hash].js      2.8 MB code   map 11.9 MB  (modulepreload)
        api-schemas-[hash].js 1.8 MB code   map 14.0 MB  (modulepreload)
```

`startupChunks()` assigns only modules that the entry already imports statically. Startup loads the same 8.87 MB, now as three parallel files, and lazy code stays lazy. A generated module moves to `api-schemas` only if it imports nothing but libraries and other generated modules. Otherwise the two chunks would import each other and could read uninitialized bindings. For example, `service-cognition/generated/tools/tool.ts` imports app code, so it stays in `app`. The new `vendor` stylesheet contains only `@font-face` rules, so CSS cascade order is unchanged.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/analytics/analytics.test.ts`
- `apps/web/src/observability/browser.test.ts`

## Prior art

_not recorded_
