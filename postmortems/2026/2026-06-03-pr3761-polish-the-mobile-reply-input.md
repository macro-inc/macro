---
pr: 3761
title: "fix(email): polish the mobile reply input"
date: 2026-06-03
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/block-email/component/FromInboxSelector.tsx"
  - "js/app/packages/core/component/RecipientSelector.tsx"
severity: user-facing
source: backfilled
---

# fix(email): polish the mobile reply input

[#3761](https://github.com/macro-inc/macro/pull/3761), merged 2026-06-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Polishes the mobile email reply input: the expanded recipients block was fixed at full width and couldn't shrink, so the from/to fields and cc/bcc buttons overflowed off-screen and collided with the reply button. Let the rows shrink and truncate, align the from/to/cc labels to one column, surface the "select more recipients" affordance on mobile (the input was otherwise an invisible target), and reduce the cramped collapsed summary to a single edit button on mobile.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
