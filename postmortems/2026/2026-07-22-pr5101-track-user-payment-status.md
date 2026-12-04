---
pr: 5101
title: "fix(analytics): track user payment status"
date: 2026-07-22
area: "analytics"
crates:
  - "web"
paths:
  - "apps/web/src/lib/analytics/analytics.ts"
  - "apps/web/src/lib/analytics/planProperties.test.ts"
  - "apps/web/src/lib/analytics/planProperties.ts"
  - "apps/web/src/routes/Root.tsx"
  - "apps/web/vitest.config.ts"
severity: user-facing
source: enriched
---

# fix(analytics): track user payment status

[#5101](https://github.com/macro-inc/macro/pull/5101), merged 2026-07-22.

## Symptom

_not recorded_

## Root cause

The analytics context did not expose the user's plan tier at event time.

## Fix

In `analytics.ts`, customer plan properties are derived from license status via `planProperties.ts`. `Root.tsx` updates the analytics context when the user's plan changes.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/analytics/planProperties.test.ts` covers license-to-plan conversion.

## Prior art

None found.
