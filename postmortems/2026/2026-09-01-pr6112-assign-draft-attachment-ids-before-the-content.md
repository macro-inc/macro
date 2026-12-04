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
source: enriched
---

# fix(email): assign draft attachment ids before the content upload

[#6112](https://github.com/macro-inc/macro/pull/6112), merged 2026-09-01.

## Symptom

Repeated draft saves during a large upload could add duplicate attachments or fail with attachment-limit errors.

## Root cause

`BaseInput.tsx` skipped files only when they had an attachment ID. The upload mutation assigned that ID after the content PUT completed, leaving a window in which the next save could add the same file.

## Fix

The attachment mutation reports the ID as soon as the draft record exists and clears it if a failed upload removes the record. `BaseInput.tsx` still waits for all in-flight content uploads before resolving a save.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/queries/email/attachment.test.tsx` adds coverage for early ID assignment and failed-upload handling.

## Prior art

None found.
