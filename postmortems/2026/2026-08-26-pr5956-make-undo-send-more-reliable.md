---
pr: 5956
title: "fix(email): make undo send more reliable"
date: 2026-08-26
area: "email"
crates:
  - "email_service"
  - "web"
paths:
  - "apps/web/src/features/block-email/component/BaseInput.tsx"
  - "apps/web/src/features/block-email/component/EmailContext.tsx"
  - "apps/web/src/features/block-email/component/compose/Compose.tsx"
  - "apps/web/src/features/block-email/util/prepareEmailBody.test.ts"
  - "apps/web/src/features/block-email/util/prepareEmailBody.ts"
  - "apps/web/src/features/block-email/util/undoSendGuard.ts"
  - "apps/web/src/lib/queries/email/thread.ts"
  - "services/email_service/src/api/email/drafts/scheduled/remove.rs"
severity: user-facing
source: backfilled
---

# fix(email): make undo send more reliable

[#5956](https://github.com/macro-inc/macro/pull/5956), merged 2026-08-26.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-email/util/prepareEmailBody.test.ts`

## Prior art

_not recorded_
