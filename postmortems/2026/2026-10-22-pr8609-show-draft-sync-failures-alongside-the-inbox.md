---
pr: 8609
title: "fix(email-compose): show draft sync failures alongside the inbox banner"
date: 2026-10-22
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/views/email-compose.test.tsx"
  - "apps/web/src/features/email-compose/views/email-compose.tsx"
severity: user-facing
source: backfilled
---

# fix(email-compose): show draft sync failures alongside the inbox banner

[#8609](https://github.com/macro-inc/macro/pull/8609), merged 2026-10-22.

## Symptom

_not recorded_

## Root cause

Follow-up to #8606, from CodeRabbit's review there. #8606 moved the draft sync status into the composer's `notice` slot as the else branch of the missing-inbox banner. When the accounts query fails or no inbox is connected, a draft held only on this device loses its failure message and Retry action.

## Fix

- `views/email-compose.tsx`: render `EmailPermissionsBanner` and the sync status together in the notice slot, each when it applies.
- `views/email-compose.test.tsx`: the layout mock now renders the notice, and a new test covers a missing inbox combined with unavailable draft sync.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-compose/views/email-compose.test.tsx`

## Prior art

_not recorded_
