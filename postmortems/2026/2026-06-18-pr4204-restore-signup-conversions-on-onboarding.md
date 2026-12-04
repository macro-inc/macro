---
pr: 4204
title: "fix(analytics): restore signup conversions on onboarding completion"
date: 2026-06-18
area: "analytics"
crates: []
paths:
  - "js/app/packages/app/component/interactive-onboarding/InteractiveOnboardingModal.tsx"
  - "js/app/packages/app/lib/analytics/leadValues.ts"
severity: user-facing
source: enriched
---

# fix(analytics): restore signup conversions on onboarding completion

[#4204](https://github.com/macro-inc/macro/pull/4204), merged 2026-06-18.

## Symptom

Desktop signups stopped sending conversion events to both ad platforms.

## Root cause

The tutorial modal change removed `lessons/launch.tsx`, which had emitted signup conversions.

## Fix

In `InteractiveOnboardingModal.tsx`, send both conversion events when the modal closes for first-time onboarding. Guard against duplicate sends and align the lead values in `leadValues.ts` with the current tiers.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#3664](https://github.com/macro-inc/macro/pull/3664): It removed the lesson that emitted the signup events.
