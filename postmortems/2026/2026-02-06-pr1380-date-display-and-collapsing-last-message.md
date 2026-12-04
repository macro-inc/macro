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
source: backfilled
---

# fix(email): Date display and collapsing last message

[#1380](https://github.com/macro-inc/macro/pull/1380), merged 2026-02-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This PR fixes two issues in the email component:

1. **Date formatting improvements** - Enhanced the short date format to include the year when displaying emails from previous years (e.g., "1/15/24" instead of just "Jan 15")

2. **Last message collapse behavior** - Fixed the issue where the last message in a thread couldn't be collapsed. Now all messages, including the last one, can be collapsed by the user.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
