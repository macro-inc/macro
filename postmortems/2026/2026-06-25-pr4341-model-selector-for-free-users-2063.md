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
source: enriched
---

# fix(ai): model selector for free users (2063)

[#4341](https://github.com/macro-inc/macro/pull/4341), merged 2026-06-25.

## Symptom

Free users could select a model disallowed by their plan. A rejected send could leave the chat spinning without opening the paywall.

## Root cause

`ChatInput.tsx` offered the full model set, and `handlePaymentError.ts` did not recognize typed forbidden errors across the error list.

## Fix

The chat picker uses plan-specific options and repairs stale choices with the plan default. `service-auth/fetch.ts` maps HTTP 403 to `FORBIDDEN`, and the payment helper handles typed and legacy HTTP errors.

## How it was found

_not recorded_

## Prevention

`js/app/packages/core/util/handlePaymentError.test.ts` verifies typed and legacy 403 detection and rejects unrelated errors and successful responses.

## Prior art

None found.
