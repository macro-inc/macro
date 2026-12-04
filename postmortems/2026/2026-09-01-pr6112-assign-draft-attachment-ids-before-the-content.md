---
pr: 6112
title: "fix(email): assign draft attachment ids before the content upload"
date: 2026-09-01
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-email/component/BaseInput.tsx"
  - "apps/web/src/features/block-email/component/compose/Compose.tsx"
  - "apps/web/src/features/block-email/component/createEmailFormState.ts"
  - "apps/web/src/lib/queries/email/attachment.test.tsx"
  - "apps/web/src/lib/queries/email/attachment.ts"
severity: user-facing
source: backfilled
---

# fix(email): assign draft attachment ids before the content upload

[#6112](https://github.com/macro-inc/macro/pull/6112), merged 2026-09-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The composer's debounced draft save only skips attachments that already have an id, but the id was recorded after the whole upload mutation settled — including the slow presigned S3 PUT — so saves during a large upload re-added the same file (repeated "Failed to save attachments" 400s past the 18MB check, silent duplicates under it). Record the id as soon as the attachment record exists, and clear it when a failed content upload removes the record so the file retries on the next save.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/queries/email/attachment.test.tsx`

## Prior art

_not recorded_
