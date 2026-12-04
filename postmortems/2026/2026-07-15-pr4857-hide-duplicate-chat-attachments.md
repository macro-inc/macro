---
pr: 4857
title: "fix(ai): hide duplicate chat attachments"
date: 2026-07-15
area: "ai"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/AI/component/input/Attachment.test.tsx"
  - "apps/web/src/lib/core/component/AI/component/input/Attachment.tsx"
  - "apps/web/src/lib/core/component/AI/component/input/ChatInput.tsx"
severity: user-facing
source: enriched
---

# fix(ai): hide duplicate chat attachments

[#4857](https://github.com/macro-inc/macro/pull/4857), merged 2026-07-15.

## Symptom

The AI composer duplicated previews for non-image attachments already shown as mentions.

## Root cause

`AttachmentList` rendered a preview for every attached entity alongside the inline
mention.

## Fix

`apps/web/src/lib/core/component/AI/component/input/Attachment.tsx` limits preview rows
to images. `ChatInput.tsx` uses the same predicate for preview visibility and still
sends the full attachment payload.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/component/AI/component/input/Attachment.test.tsx` checks that
images render without duplicate previews for mentioned entities.

## Prior art

None found.
