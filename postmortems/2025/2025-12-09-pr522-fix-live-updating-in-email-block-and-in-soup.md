---
pr: 522
title: "fix(emails/soup): fix live updating in email block and in soup"
date: 2025-12-09
area: "emails/soup"
crates: []
paths:
  - "js/app/packages/app/component/Soup.tsx"
  - "js/app/packages/block-email/component/Email.tsx"
  - "js/app/packages/notifications/notification-helpers.ts"
  - "js/app/packages/notifications/notification-source.ts"
severity: user-facing
source: enriched
---

# fix(emails/soup): fix live updating in email block and in soup

[#522](https://github.com/macro-inc/macro/pull/522), merged 2025-12-09.

## Symptom

New email did not reliably appear live in the open email block or Soup.

## Root cause

 `createEffectOnEntityTypeNotification` observed fetched notification history as well as incoming events. The email block also read `thread_id` from metadata where the mapped new-email notification exposes `threadId`.

## Fix

The notification source exposes a subscription for incoming notifications and the helper subscribes with cleanup. `Email.tsx` checks `isNewEmail` and refetches the matching thread. `Soup.tsx` invalidates the shared entity query on incoming email notifications.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
