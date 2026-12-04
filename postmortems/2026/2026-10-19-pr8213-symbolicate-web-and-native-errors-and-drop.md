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
source: enriched
---

# fix(observability): symbolicate web and native errors and drop browser noise

[#8213](https://github.com/macro-inc/macro/pull/8213), merged 2026-10-19.

## Symptom

Web errors could remain minified, native frames could fail symbolication, and noisy errors reached telemetry. iOS also lacked a Datadog exporter.

## Root cause

The web entry source map exceeded the collector limit, native source URLs could not be fetched, and filtering required exact matches for errors whose messages varied. The iOS build omitted exporter configuration.

## Fix

Split startup chunks to fit source-map limits and add build checks. Update source mapping and noise filtering for web and native errors, and pass exporter configuration into iOS builds.

## How it was found

Source-map rejection logs, unresolved native frames, and repeated telemetry noise exposed the issues.

## Prevention

Updated `analytics.test.ts` and `observability/browser.test.ts` and added build-time map checks.

## Prior art

None found.
