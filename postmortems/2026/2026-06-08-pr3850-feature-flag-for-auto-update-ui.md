---
pr: 3850
title: "fix: feature flag for auto-update ui"
date: 2026-06-08
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/settings/Account.tsx"
  - "js/app/packages/core/constant/featureFlags.ts"
severity: user-facing
source: enriched
---

# fix: feature flag for auto-update ui

[#3850](https://github.com/macro-inc/macro/pull/3850), merged 2026-06-08.

## Symptom

_not recorded_

## Root cause

`settings/Account.tsx` used a static auto-update UI flag.

## Fix

Add the `disable-auto-update-ui` flag in `featureFlags.ts` and preserve the explicit environment override. Read the feature flag reactively in Account Settings so it can hide the controls.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#3094](https://github.com/macro-inc/macro/pull/3094): Previously changed the mobile auto-update UI.
