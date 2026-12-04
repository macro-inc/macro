---
pr: 5044
title: "fix(email): open search thread results at latest message expanded"
date: 2026-07-20
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-email/component/Email.tsx"
  - "apps/web/src/features/next-soup/utils.ts"
severity: user-facing
source: backfilled
---

# fix(email): open search thread results at latest message expanded

[#5044](https://github.com/macro-inc/macro/pull/5044), merged 2026-07-20.

## Symptom

_not recorded_

## Root cause

- `openEntityInSplitFromUnifiedList` promoted the row's best snippet hit into a navigation target for email rows, setting the `email_message_id` param. The email block then scrolled to that (often oldest) matched message.
- Messages only render expanded when they are the last message, unread, or manually expanded — so the targeted old message also appeared collapsed.

## Fix

Clicking an email thread row in search results landed at the oldest matched message with every message collapsed. It now behaves like opening a thread from the soup view (Superhuman-style): land on the newest message (or first unread), which renders expanded.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
