---
pr: 1380
title: "fix(email): Date display and collapsing last message"
date: 2026-02-06
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/CollapsedMessage.tsx"
  - "js/app/packages/block-email/component/Email.tsx"
  - "js/app/packages/block-email/component/EmailContext.tsx"
  - "js/app/packages/block-email/component/EmailMessageTopBar.tsx"
  - "js/app/packages/block-email/component/MessageList.tsx"
severity: user-facing
source: enriched
---

# fix(email): Date display and collapsing last message

[#1380](https://github.com/macro-inc/macro/pull/1380), merged 2026-02-06.

## Symptom

Email dates from previous years omitted the year. The final message in a thread could not be collapsed.

## Root cause

The short date formatting omitted the year, and `Email.tsx` explicitly excluded the last message from its collapse handler.

## Fix

`EmailMessageTopBar.tsx` formats dates from other years with a two-digit year, and `CollapsedMessage.tsx` reuses that formatter. `EmailContext.tsx` centralizes expansion state so manual toggles take precedence over the default for the last and unread messages.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
