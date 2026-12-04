---
pr: 7118
title: "fix(analytics): disable Meta pixel in native apps"
date: 2026-09-28
area: "analytics"
crates:
  - "web"
paths:
  - "apps/web/src/lib/analytics/analytics.test.ts"
  - "apps/web/src/lib/analytics/analytics.ts"
severity: user-facing
source: backfilled
---

# fix(analytics): disable Meta pixel in native apps

[#7118](https://github.com/macro-inc/macro/pull/7118), merged 2026-09-28.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Native app users report unexpectedly opening Facebook while interacting with the app. Meta's browser pixel can send events through hidden frames, and the native navigation handler can treat those loads as external links.

Disable Meta pixel initialization, events, identification, and page views in Tauri apps (iOS, Android, and desktop). Keep desktop/mobile web tracking enabled and preserve Google and PostHog calls when `fbq` is absent.

Validation:
- Analytics suite: 17 tests passed, including native-platform and desktop/mobile web regression coverage.
- `just check` passed.
- `bun run type-check` passed.
- Safari harness using the analytics module: simulated native mode injects no Meta script/image and keeps Google/PostHog calls working; mobile-web mode retains Meta calls. External tracking requests were blocked during verification.

The reported redirect has not been reproduced or confirmed fixed on a physical device. This change removes the suspected Meta trigger; it does not change the native navigation handler.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/analytics/analytics.test.ts`

## Prior art

_not recorded_
