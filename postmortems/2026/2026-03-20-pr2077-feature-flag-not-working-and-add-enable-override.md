---
pr: 2077
title: "fix(posthog): feature flag not working and add enable override"
date: 2026-03-20
area: "posthog"
crates: []
paths:
  - "js/app/packages/app/lib/analytics/posthog.tsx"
  - "js/app/packages/core/auth/logout.ts"
severity: user-facing
source: enriched
---

# fix(posthog): feature flag not working and add enable override

[#2077](https://github.com/macro-inc/macro/pull/2077), merged 2026-03-20.

## Symptom

A component behind an enabled feature flag could render its fallback if the flag had no payload.

## Root cause

`ShowFeatureFlag` used both `enabled` and payload truthiness as the visibility condition.

## Fix

`posthog.tsx` gates rendering on `enabled` and allows children to receive an undefined payload. `useFeatureFlag` accepts `enabledOverride` and computes the payload fallback separately. Logout also resets analytics state.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
