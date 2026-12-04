---
pr: 2889
title: "fix[mobile]: first page splash nits"
date: 2026-04-27
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/component/Root.tsx"
  - "js/app/packages/app/component/interactive-onboarding/InteractiveOnboarding.tsx"
  - "js/app/packages/app/component/interactive-onboarding/MobileWebWelcome.tsx"
  - "js/app/packages/app/component/interactive-onboarding/lessons/welcome.tsx"
severity: user-facing
source: enriched
---

# fix[mobile]: first page splash nits

[#2889](https://github.com/macro-inc/macro/pull/2889), merged 2026-04-27.

## Symptom

The first onboarding screen had incorrect height and excess padding on mobile.

## Root cause

`Root.tsx` set the route wrapper to `h-dvh`, and `InteractiveOnboarding.tsx` used the same padding at all widths.

## Fix

`Root.tsx` uses the parent height for the route wrapper, and `InteractiveOnboarding.tsx` reduces padding at small widths. `MobileWebWelcome.tsx` and `lessons/welcome.tsx` also update the welcome copy's punctuation and styling.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
