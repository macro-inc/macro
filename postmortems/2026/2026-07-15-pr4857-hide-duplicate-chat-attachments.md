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
source: backfilled
---

# fix(ai): hide duplicate chat attachments

[#4857](https://github.com/macro-inc/macro/pull/4857), merged 2026-07-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Hides duplicate non-image attachment previews from the AI composer for task cC3V94k1mYzC2dfkxfw3b while preserving image previews and the full request payload.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/AI/component/input/Attachment.test.tsx`

## Prior art

_not recorded_
