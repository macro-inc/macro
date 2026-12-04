---
pr: 136
title: "fix: email forwarding behavior"
date: 2025-11-14
area: "repo"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/block-email/component/EmailInput.tsx"
  - "js/app/packages/block-email/component/createEmailFormState.ts"
severity: user-facing
source: backfilled
---

# fix: email forwarding behavior

[#136](https://github.com/macro-inc/macro/pull/136), merged 2025-11-14.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

setting an email reply type to forward now automatically appends the forwarded email into your input reply. additionally, we allow you to send blank emails, to match gmail behavior.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
