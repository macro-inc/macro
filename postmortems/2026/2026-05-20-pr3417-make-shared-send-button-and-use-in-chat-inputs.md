---
pr: 3417
title: "fix(ui): make shared send button and use in chat inputs"
date: 2026-05-20
area: "ui"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/NewCallButton.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/create-button-style.ts"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-create-button.tsx"
  - "js/app/packages/block-channel/component/Compose.tsx"
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/block-email/component/EmailInput.tsx"
  - "js/app/packages/block-email/component/compose/Compose.tsx"
  - "js/app/packages/block-email/component/compose/ComposeToolbar.tsx"
  - "js/app/packages/block-md/component/DiscussionInput.tsx"
  - "js/app/packages/channel/Input/SendAction.tsx"
  - "js/app/packages/core/component/AI/component/input/ChatInput.tsx"
  - "js/app/packages/core/component/AI/component/message/EmptyChatState.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/core/MarkdownTextarea.tsx"
  - "js/app/packages/ui/components/SendButton.tsx"
  - "js/app/packages/ui/index.ts"
severity: user-facing
source: enriched
---

# fix(ui): make shared send button and use in chat inputs

[#3417](https://github.com/macro-inc/macro/pull/3417), merged 2026-05-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`ui/components/SendButton.tsx` adds a shared send control and exports it from the UI package. Adopt it in channel, email, discussion, and AI composers, including their pending states.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
