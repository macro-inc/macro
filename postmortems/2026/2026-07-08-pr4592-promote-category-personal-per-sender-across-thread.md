---
pr: 4592
title: "fix(email): promote CATEGORY_PERSONAL per-sender across thread"
date: 2026-07-08
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/EmailContext.tsx"
  - "js/app/packages/block-email/component/EmailMessageBody.tsx"
  - "js/app/packages/block-email/component/MessageContainer.tsx"
severity: user-facing
source: enriched
---

# fix(email): promote CATEGORY_PERSONAL per-sender across thread

[#4592](https://github.com/macro-inc/macro/pull/4592), merged 2026-07-08.

## Symptom

Messages from one sender in an email thread could alternate between a white card and theme-adaptive rendering.

## Root cause

The message body treated `CATEGORY_PERSONAL` as a per-message signal, although the provider could classify otherwise similar messages differently.

## Fix

`EmailContext.tsx` builds a reactive set of senders who have a personal-labeled message in the thread. `MessageContainer` passes the set to `EmailMessageBody`, which applies personal rendering consistently to each matching sender.

## How it was found

A user reported a thread with different rendering across similar messages from one sender.

## Prevention

No new regression test added.

## Prior art

None found.
