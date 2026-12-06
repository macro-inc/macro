---
pr: 3731
title: "fix(email): scope recipient self-exclusion to the active sending inbox"
date: 2026-06-03
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/block-email/component/compose/ComposeRecipients.tsx"
  - "js/app/packages/core/component/RecipientSelector.tsx"
severity: user-facing
source: enriched
---

# fix(email): scope recipient self-exclusion to the active sending inbox

[#3731](https://github.com/macro-inc/macro/pull/3731), merged 2026-06-03.

## Symptom

When sending from a secondary inbox, the signed-in account was unavailable as a recipient. An already selected self-address could also disappear from the recipient chips.

## Root cause

`RecipientSelector` used the signed-in address for its exclusion and removed it from the options used to render chips.

## Fix

Pass the active sending address from `BaseInput.tsx` and `ComposeRecipients.tsx`. `RecipientSelector.tsx` uses it for exclusion and retains options for already selected addresses.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
