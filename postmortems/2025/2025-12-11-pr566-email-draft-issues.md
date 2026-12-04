---
pr: 566
title: "fix: email draft issues"
date: 2025-12-11
area: "repo"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/block-email/component/Email.tsx"
  - "js/app/packages/block-email/component/EmailContext.tsx"
  - "js/app/packages/block-email/component/EmailInput.tsx"
  - "js/app/packages/block-email/component/EmailMessageTopBar.tsx"
  - "js/app/packages/block-email/component/MessageContainer.tsx"
  - "js/app/packages/block-email/signal/emailDraft.ts"
  - "js/app/packages/block-email/util/getHeaderValue.spec.ts"
  - "js/app/packages/block-email/util/getHeaderValue.ts"
severity: user-facing
source: backfilled
---

# fix: email draft issues

[#566](https://github.com/macro-inc/macro/pull/566), merged 2025-12-11.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

There was email logic that relied on non-reactive, immediate availability of data, which our new query pattern broke.

This has been fixed, and the draft saving logic has been cleaned up.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `js/app/packages/block-email/util/getHeaderValue.spec.ts`

## Prior art

_not recorded_
