---
pr: 3551
title: "fix(settings): restore subscription tier svg animation"
date: 2026-05-26
area: "settings"
crates: []
paths:
  - "js/app/packages/app/component/paywall/PaywallComponentLegacy.tsx"
  - "js/app/packages/app/component/paywall/PaywallComponentNew.tsx"
  - "js/app/packages/app/component/paywall/PaywallTeamOwnerView.tsx"
  - "js/app/packages/app/component/paywall/SubscriptionTier.tsx"
severity: user-facing
source: enriched
---

# fix(settings): restore subscription tier svg animation

[#3551](https://github.com/macro-inc/macro/pull/3551), merged 2026-05-26.

## Symptom

The subscription tier badge animation needed to be restored.

## Root cause

`SubscriptionTier.tsx` delegated its display to `LogoProgress` with numeric tier and total values.

## Fix

Render the tier SVG directly using tier-based activation for its segments. Remove the `total` prop from the legacy, new, and team-owner paywall call sites.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
