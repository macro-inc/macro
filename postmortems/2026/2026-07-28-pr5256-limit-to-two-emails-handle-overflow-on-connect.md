---
pr: 5256
title: "fix(onboarding): limit to two emails, handle overflow on connect summary"
date: 2026-07-28
area: "onboarding"
crates:
  - "web"
paths:
  - "apps/web/src/features/setup/flow/EmailStep.tsx"
  - "apps/web/src/features/setup/flow/OnboardingFlow.tsx"
severity: user-facing
source: enriched
---

# fix(onboarding): limit to two emails, handle overflow on connect summary

[#5256](https://github.com/macro-inc/macro/pull/5256), merged 2026-07-28.

## Symptom

Onboarding offered more than the two email connections supported by the base plan, and the connection summary could overflow.

## Root cause

`EmailStep.tsx` kept offering another slot for any nonempty link list. `OnboardingFlow.tsx` put scrolling on the outer shell around vertically centered content.

## Fix

`EmailStep` stops offering slots at two connected accounts. `FlowContent` confines vertical scrolling to the inner step layout so overflowing summary content can be reached.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
