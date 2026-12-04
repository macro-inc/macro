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
source: backfilled
---

# fix(email): Email scroll jumping, suspense issues, and refactor

[#770](https://github.com/macro-inc/macro/pull/770), merged 2026-01-05.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Solves an issue where on initial load of an email thread, the container would scroll to the top of the thread after a second or two. 

This was caused by the `EmailDebouncedReadMarker` performing a mutation to mark the email as seen and that mutation invalidating the query of the email thread and triggering suspense. Adding a check for whether the email is actually unread prevents the unnecessary mutation for already read emails.

However, there were more issues with Suspense because of the places where query data was being read so this PR also refactors the implementation for email threads and cleans up some logic. In addition, email threads are now being displayed in reverse order — using `flex-direction: 'column-reverse'` on the container and `toReversed` on the data list — like channels so that the scroll position always start from the bottom and we can avoid some unnecessary jumping.

Other fixes/additions:
- Fixed `MarkdownTextarea` calling `props.onChange` too eagerly when nothing had changed except the initial value being set
- Adds query options to `useThreadQuery` to make it more flexible and overloads the function to fix the typing of the return result
- Fixed an issue where the full html for an email was being shown when it wasn't actually the first in the thread, just the first in the visible list. This was causing the "quoted text" to show for no reason

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
