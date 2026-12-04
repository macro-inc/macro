---
pr: 3273
title: "fix(ai): mobile overflow"
date: 2026-05-14
area: "ai"
crates: []
paths:
  - "js/app/packages/core/component/AI/component/input/Attachment.tsx"
  - "js/app/packages/core/component/AI/component/message/UserMessage.tsx"
severity: user-facing
source: enriched
---

# fix(ai): mobile overflow

[#3273](https://github.com/macro-inc/macro/pull/3273), merged 2026-05-14.

## Symptom

AI attachment previews could overflow on mobile.

## Root cause

The `ChatAttachment` wrapper lacked width constraints, and the `UserMessage` attachment column allowed previews to exceed their available space.

## Fix

Allow `ChatAttachment` to shrink and cap its maximum width. In `UserMessage.tsx`, constrain the attachment column and clip individual `ItemPreview` wrappers.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
