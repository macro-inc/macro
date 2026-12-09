---
pr: 3060
title: "fix(ui): update all settings tabs"
date: 2026-05-05
area: "ui"
crates: []
paths:
  - "js/app/packages/app/component/paywall/PaywallComponent.tsx"
  - "js/app/packages/app/component/paywall/SubscriptionTier.tsx"
  - "js/app/packages/app/component/paywall/plans.ts"
  - "js/app/packages/app/component/settings/Account.tsx"
  - "js/app/packages/app/component/settings/Appearance.tsx"
  - "js/app/packages/app/component/settings/MobileApp.tsx"
  - "js/app/packages/app/component/settings/Settings.tsx"
  - "js/app/packages/app/component/settings/Shortcuts.tsx"
  - "js/app/packages/app/component/settings/Subscription.tsx"
  - "js/app/packages/app/component/settings/Team.tsx"
  - "js/app/packages/macro-icons/cover.svg"
  - "js/app/packages/macro-icons/macro-brand-loader copy.svg"
  - "js/app/packages/macro-icons/macro-subscription.svg"
  - "js/app/packages/theme/components/ThemeEditorAdvanced.tsx"
  - "js/app/packages/theme/components/ThemeEditorBasic.tsx"
  - "js/app/packages/theme/components/ThemeTools.tsx"
  - "js/app/packages/ui/components/Button.tsx"
  - "js/app/packages/ui/components/Keyboard.tsx"
  - "js/app/packages/ui/index.ts"
severity: user-facing
source: enriched
---

# fix(ui): update all settings tabs

[#3060](https://github.com/macro-inc/macro/pull/3060), merged 2026-05-05.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`PaywallComponent.tsx` uses a new `SubscriptionTier.tsx` indicator and updates the plan selection layout. `plans.ts` reorganizes the AI tool-call and agent rows, and `Account.tsx` integrates paywall and settings state.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
