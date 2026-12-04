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
source: backfilled
---

# fix(analytics): restore signup conversions on onboarding completion

[#4204](https://github.com/macro-inc/macro/pull/4204), merged 2026-06-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

PR #3664 (tutorial modal) deleted lessons/launch.tsx, which fired the Meta CompleteRegistration and Google Ads signup conversions on signup. Since then, desktop signups have sent zero conversions to either ad platform.

Restore the conversions at the modal's setOpen(false) chokepoint — the single exit every completion path routes through (finish lessons, skip tutorial, or dismiss) — rather than on state.isFinished(), which the now-optional tour lets most users bypass. Guarded against double-firing since we send no dedup id, and gated on isFirstTimeOnboarding so replays don't re-fire.

Also collapse SIGNUP_LEAD_VALUE_BY_TIER to the current free/premium tiers (premium $300, free $20); the old free/haiku/sonnet/opus map no longer matches the plan system and left the values dead.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
