---
pr: 3203
title: "fix(onboarding): stripe return url not handled properly"
date: 2026-05-12
area: "onboarding"
crates: []
paths:
  - "js/app/packages/app/component/interactive-onboarding/InteractiveOnboarding.tsx"
  - "js/app/packages/app/component/interactive-onboarding/lessons/choose-plan.tsx"
  - "js/app/packages/app/component/interactive-onboarding/lessons/invite-team.tsx"
  - "js/app/packages/app/component/interactive-onboarding/lessons/review-pay.tsx"
  - "js/app/packages/app/component/interactive-onboarding/lessons/team-choice.tsx"
severity: user-facing
source: backfilled
---

# fix(onboarding): stripe return url not handled properly

[#3203](https://github.com/macro-inc/macro/pull/3203), merged 2026-05-12.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This updates the lessons for teams and review pay to be skipped after the user returns successfully from stripe checkout. We switch to use `findLast` because there are not multiple consecutive lessons that need to be marked complete.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
