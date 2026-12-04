---
pr: 629
title: "fix(email): Email compose and reply styling issues"
date: 2025-12-15
area: "email"
crates: []
paths:
  - "js/app/packages/block-channel/component/FormatRibbon.tsx"
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/block-email/component/ComposeEmailInput.tsx"
severity: user-facing
source: backfilled
---

# fix(email): Email compose and reply styling issues

[#629](https://github.com/macro-inc/macro/pull/629), merged 2025-12-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fixes `FormatRibbon` going out of bounds in `BaseInput` when replying to emails
Fixes styling for dropdown next to Send button in `BaseInput`
Changes copy of Send button in `BaseInput` to "Send & done" to make it clear what the button does

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
