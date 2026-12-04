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
source: enriched
---

# fix(onboarding): stripe return url not handled properly

[#3203](https://github.com/macro-inc/macro/pull/3203), merged 2026-05-12.

## Symptom

Returning from successful checkout could leave the Teams and Review Pay onboarding lessons incomplete.

## Root cause

`InteractiveOnboarding.tsx` used `find` to select the first lesson that matched the return parameter.

## Fix

The return handler uses `findLast` so progression can advance through the final consecutive lesson completed by checkout. The lesson definitions recognize that checkout return.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
