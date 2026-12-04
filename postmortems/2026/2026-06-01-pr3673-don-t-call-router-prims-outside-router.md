---
pr: 3673
title: "fix(onboarding): don't call router prims outside router"
date: 2026-06-01
area: "onboarding"
crates: []
paths:
  - "js/app/packages/app/component/interactive-onboarding/InteractiveOnboarding.tsx"
severity: user-facing
source: enriched
---

# fix(onboarding): don't call router prims outside router

[#3673](https://github.com/macro-inc/macro/pull/3673), merged 2026-06-01.

## Symptom

Onboarding could run where the router context was unavailable.

## Root cause

`InteractiveOnboardingInner` in `InteractiveOnboarding.tsx` called `useLocation` and `useNavigate` outside the router.

## Fix

It reads query parameters from the browser location, using an empty string outside the browser. Completion uses `window.location.replace(ROUTER_BASE)` to leave onboarding.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
