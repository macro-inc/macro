---
pr: 29
title: "fix: onboarding routing"
date: 2025-11-10
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/HelpDrawer.tsx"
  - "js/app/packages/app/component/Layout.tsx"
  - "js/app/packages/app/component/Onboarding.tsx"
  - "js/app/packages/app/component/QuickCreateMenu.tsx"
  - "js/app/packages/app/component/Root.tsx"
  - "js/app/packages/app/component/UnifiedListEmptyState.tsx"
  - "js/app/packages/app/component/UnifiedListView.tsx"
  - "js/app/packages/app/component/settings/Account.tsx"
  - "js/app/packages/app/constants/defaultRoute.ts"
  - "js/app/packages/app/signal/emailAuth.ts"
severity: user-facing
source: enriched
---

# fix: onboarding routing

[#29](https://github.com/macro-inc/macro/pull/29), merged 2025-11-10.

## Symptom

Completing onboarding navigated to a different route from the app default. Completing email authorization could also initialize an existing connection again.

## Root cause

The onboarding handler in `Onboarding.tsx` hardcoded `/unified-list` while `Root.tsx` used `/component/unified-list`. The success callback in `connectEmail` called initialization without checking the email service's links.

## Fix

Both entry points now read `DEFAULT_ROUTE` from `constants/defaultRoute.ts`. In `signal/emailAuth.ts`, `connectEmail` refreshes the email links after authorization and returns after updating user state if a link already exists.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
