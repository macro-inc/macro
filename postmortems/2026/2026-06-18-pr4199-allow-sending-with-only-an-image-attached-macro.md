---
pr: 4199
title: "fix(chat): allow sending with only an image attached (macro-1912)"
date: 2026-06-18
area: "chat"
crates: []
paths:
  - "js/app/packages/core/component/AI/component/input/ChatInput.tsx"
  - "js/app/packages/core/component/AI/component/message/UserMessage.tsx"
severity: user-facing
source: enriched
---

# fix(chat): allow sending with only an image attached (macro-1912)

[#4199](https://github.com/macro-inc/macro/pull/4199), merged 2026-06-18.

## Symptom

The AI composer disabled Send when an image or file was attached and the text field was empty.

## Root cause

`canSendMessage` in `ChatInput.tsx` required nonempty text without checking the attachment list.

## Fix

Allow sending with text or an attachment, while continuing to block during generation or upload. In `UserMessage.tsx`, treat whitespace-only content as absent so an attachment-only message has no empty text body.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
