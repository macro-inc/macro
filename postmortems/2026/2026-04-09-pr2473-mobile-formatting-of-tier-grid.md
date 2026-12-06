---
pr: 2473
title: "Fix mobile formatting of tier grid"
date: 2026-04-09
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/component/interactive-onboarding/lessons/choose-plan.tsx"
  - "js/app/packages/app/component/paywall/PaywallComponent.tsx"
  - "js/app/packages/app/component/paywall/PlanGrid.tsx"
severity: user-facing
source: enriched
---

# Fix mobile formatting of tier grid

[#2473](https://github.com/macro-inc/macro/pull/2473), merged 2026-04-09.

## Symptom

The plan grid could appear with the desktop layout on a mobile viewport.

## Root cause

`PlanGrid.tsx` selected its layout by touch capability.

## Fix

Use `isMobile()` to stack cards, center their contents, and adjust the feature list on mobile. Give each card and its footer full width, and update the onboarding and paywall renderers to use the revised layout.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
