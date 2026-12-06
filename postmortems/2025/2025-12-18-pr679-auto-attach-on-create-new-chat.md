---
pr: 679
title: "fix(ai): auto attach on create new chat"
date: 2025-12-18
area: "ai"
crates: []
paths:
  - "js/app/packages/app/component/rightbar/Rightbar.tsx"
  - "js/app/packages/core/component/AI/component/AIChatEmptyState.tsx"
  - "js/app/packages/core/component/AI/component/input/SendMessageButton.tsx"
  - "js/app/packages/core/component/AI/component/input/useChatInput.tsx"
severity: user-facing
source: enriched
---

# fix(ai): auto attach on create new chat

[#679](https://github.com/macro-inc/macro/pull/679), merged 2025-12-18.

## Symptom

Creating a new chat from the right bar dropped the automatically attached context.

## Root cause

The new-chat path in `RightbarWrapper` explicitly cleared the attachment state and initialized the chat with an empty attachment array.

## Fix

Capture `attachments()` and reuse it in the right bar state and new chat payload. The diff also updates the new-chat tooltip and simplifies the chat empty state.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#666](https://github.com/macro-inc/macro/pull/666): Earlier fixes for the automatic chat attachment flow.
