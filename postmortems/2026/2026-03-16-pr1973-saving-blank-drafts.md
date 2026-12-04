---
pr: 1973
title: "fix(email): Saving blank drafts"
date: 2026-03-16
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/block-email/component/Compose.tsx"
  - "js/app/packages/block-email/util/prepareEmailBody.ts"
severity: user-facing
source: backfilled
---

# fix(email): Saving blank drafts

[#1973](https://github.com/macro-inc/macro/pull/1973), merged 2026-03-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Extract `hasDraftContent()` helper to determine if a draft has meaningful user content worth saving
- Prevent saving drafts that only contain auto-filled reply/forward subjects (e.g. `Re:`, `Fwd:`) with no body or attachments
- Deduplicate the blank-draft check logic shared between `BaseInput` and `Compose`

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
