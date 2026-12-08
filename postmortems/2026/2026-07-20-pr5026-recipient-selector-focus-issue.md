---
pr: 5026
title: "fix(ios): recipient selector focus issue"
date: 2026-07-20
area: "ios"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-email/component/BaseInput.tsx"
  - "apps/web/src/features/block-email/component/MobileEmailComposeDrawer.tsx"
  - "apps/web/src/lib/core/component/RecipientSelector.tsx"
severity: user-facing
source: enriched
---

# fix(ios): recipient selector focus issue

[#5026](https://github.com/macro-inc/macro/pull/5026), merged 2026-07-20.

## Symptom

The recipient selector had focus problems in the mobile email composer.

## Root cause

_not recorded_

## Fix

Pass the compose portal scope through the recipient fields in `BaseInput.tsx`. Update combobox content placement in `RecipientSelector.tsx` and use the pointer-down outside-close strategy for the mobile drawer.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
