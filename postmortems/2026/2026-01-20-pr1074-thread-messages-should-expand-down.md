---
pr: 1074
title: "fix(email): thread messages should expand down"
date: 2026-01-20
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/EmailContext.tsx"
  - "js/app/packages/block-email/component/MessageContainer.tsx"
  - "js/app/packages/block-email/component/MessageList.tsx"
severity: user-facing
source: backfilled
---

# fix(email): thread messages should expand down

[#1074](https://github.com/macro-inc/macro/pull/1074), merged 2026-01-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

This PR updates the expansion logic for email thread messages to maintain the scroll position of when the thread was no expanded. This makes it so the thread looks like it's expanding down instead of up and helps makes sure the top of the message is in view.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
