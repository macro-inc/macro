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
source: enriched
---

# fix(analytics): disable Meta pixel in native apps

[#7118](https://github.com/macro-inc/macro/pull/7118), merged 2026-09-28.

## Symptom

Native app users reported that Facebook opened unexpectedly while they used the app.

## Root cause

_not recorded_

## Fix

Gate Meta pixel initialization and calls on `!isTauri()` in `analytics.ts`. Preserve web pixel tracking and let native Google and PostHog analytics run without the pixel object.

## How it was found

Users reported unexpected external navigation.

## Prevention

`apps/web/src/lib/analytics/analytics.test.ts` covers native suppression and desktop and mobile web behavior.

## Prior art

None found.
