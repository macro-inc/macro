---
pr: 4341
title: "fix(ai): model selector for free users (2063)"
date: 2026-06-25
area: "ai"
crates: []
paths:
  - "js/app/packages/core/component/AI/component/input/ChatInput.tsx"
  - "js/app/packages/core/component/AI/constant/model.ts"
  - "js/app/packages/core/util/handlePaymentError.test.ts"
  - "js/app/packages/core/util/handlePaymentError.ts"
  - "js/app/packages/service-clients/service-auth/fetch.ts"
severity: user-facing
source: backfilled
---

# fix(ai): model selector for free users (2063)

[#4341](https://github.com/macro-inc/macro/pull/4341), merged 2026-06-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Defaults free users to Haiku, gives free and paid users different model selector lists, and reliably opens the paywall on a 403 instead of spinning forever.

Task: 2063 (019f0001-c15e-7c31-80d5-64202c2a3410)

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `js/app/packages/core/util/handlePaymentError.test.ts`

## Prior art

_not recorded_
