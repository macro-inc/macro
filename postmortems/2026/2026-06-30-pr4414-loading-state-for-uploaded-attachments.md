---
pr: 4414
title: "fix(ai): loading state for uploaded attachments"
date: 2026-06-30
area: "ai"
crates: []
paths:
  - "js/app/packages/core/component/AI/component/input/Attachment.tsx"
  - "js/app/packages/core/component/AI/util/attachment.ts"
severity: user-facing
source: enriched
---

# fix(ai): loading state for uploaded attachments

[#4414](https://github.com/macro-inc/macro/pull/4414), merged 2026-06-30.

## Symptom

Documents dragged into an AI chat or selected from its attach menu showed no progress indicator while uploading.

## Root cause

The second branch of `UploadingAttachment` in `Attachment.tsx` handled only document-storage images, already matched by the first image branch. Non-images matched neither.

## Fix

`UploadingAttachment` renders a spinner and filename chip for non-images and keeps the existing image branch. `util/attachment.ts` removes the unused `isDssImage` helper.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
