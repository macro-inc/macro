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
source: backfilled
---

# fix(chat): allow sending with only an image attached (macro-1912)

[#4199](https://github.com/macro-inc/macro/pull/4199), merged 2026-06-18.

## Symptom

The chat input box grayed out and would not let the user send a message when an image (or other file) was attached but the text field was empty.

## Root cause

In `ChatInput.tsx`, `canSendMessage()` required non-empty text:

```ts
const canSendMessage = () =>
  !isEmptyInput() && !generating() && !hasUploadingAttachments();
```

So the send button stayed disabled whenever the text was empty, regardless of attachments.

## Fix

Allow sending when there is text **or** at least one attached file, while keeping send disabled when there is neither (and still blocking while generating or while uploads are in flight):

```ts
const hasAttachedFiles = () => attachments.attached().length > 0;
const canSendMessage = () =>
  (!isEmptyInput() || hasAttachedFiles()) &&
  !generating() &&
  !hasUploadingAttachments();
```

## How it was found

_not recorded_

## Prevention

- `bun run type-check` passes in `js/app`.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## Prior art

_not recorded_
