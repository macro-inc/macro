---
pr: 3094
title: "fix[mobile]: ui for auto-update"
date: 2026-05-06
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/component/settings/Account.tsx"
  - "js/app/packages/core/constant/featureFlags.ts"
severity: user-facing
source: enriched
---

# fix[mobile]: ui for auto-update

[#3094](https://github.com/macro-inc/macro/pull/3094), merged 2026-05-06.

## Symptom

The mobile Account settings showed the app bundle update row without a feature gate.

## Root cause

The mobile settings branch in `Account.tsx` rendered `BundleUpdateRow` directly.

## Fix

Add the default-off `ENABLE_AUTO_UPDATE_UI` flag in `featureFlags.ts`. Use it to gate `BundleUpdateRow` in Account settings.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
