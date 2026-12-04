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
source: backfilled
---

# fix(email): scope recipient self-exclusion to the active sending inbox

[#3731](https://github.com/macro-inc/macro/pull/3731), merged 2026-06-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Treats the active sending inbox (not the signed-in account) as "self" in the recipient selector, so the user's own account is a selectable, resolvable recipient when sending from another inbox. Keeps an already-selected self-address in the options collection so its chip still renders (the combobox only renders chips for addresses present in options), and drops the grab cursor from recipient chips.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
