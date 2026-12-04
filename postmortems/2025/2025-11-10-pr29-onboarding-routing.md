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
source: backfilled
---

# fix: onboarding routing

[#29](https://github.com/macro-inc/macro/pull/29), merged 2025-11-10.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Fixed onboarding routing to use same default route as app
- Don't try to re-initialize your email connection if already connected

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
