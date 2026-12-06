---
pr: 770
title: "fix(email): Email scroll jumping, suspense issues, and refactor"
date: 2026-01-05
area: "email"
crates: []
paths:
  - "js/app/packages/app/component/Soup.tsx"
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/block-email/component/Block.tsx"
  - "js/app/packages/block-email/component/Email.tsx"
  - "js/app/packages/block-email/component/EmailContext.tsx"
  - "js/app/packages/block-email/component/EmailInput.tsx"
  - "js/app/packages/block-email/component/EmailMessageBody.tsx"
  - "js/app/packages/block-email/component/EmailMessageTopBar.tsx"
  - "js/app/packages/block-email/component/MessageContainer.tsx"
  - "js/app/packages/block-email/component/MessageList.tsx"
  - "js/app/packages/block-email/component/createEmailFormState.ts"
  - "js/app/packages/block-email/util/scrollToMessage.ts"
  - "js/app/packages/core/component/LexicalMarkdown/component/core/MarkdownTextarea.tsx"
  - "js/app/packages/notifications/components/DebouncedNotificationReadMarker.tsx"
  - "js/app/packages/queries/email/thread.ts"
severity: user-facing
source: enriched
---

# fix(email): Email scroll jumping, suspense issues, and refactor

[#770](https://github.com/macro-inc/macro/pull/770), merged 2026-01-05.

## Symptom

A loaded email thread could jump back to the top after a second or two. A message could also display quoted text when it was merely the first visible message.

## Root cause

The mark-seen mutation invalidated thread data and triggered Suspense even for already-read email. The message body logic treated the first visible message as the first in the full thread.

## Fix

Guard the debounced mark-seen mutation so it runs for unread email. Move thread state into `EmailContext.tsx`, reverse the data and CSS column direction so the initial view starts at the bottom, and use the actual thread position for full HTML rendering. Also suppress initial-value change notifications in `MarkdownTextarea`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
