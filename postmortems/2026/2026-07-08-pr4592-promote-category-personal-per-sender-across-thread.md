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
source: backfilled
---

# fix(email): promote CATEGORY_PERSONAL per-sender across thread

[#4592](https://github.com/macro-inc/macro/pull/4592), merged 2026-07-08.

## Symptom

Whether an email gets theme-adaptive rendering (background stripping, color remapping) or the as-designed white card depends on Gmail's `CATEGORY_PERSONAL` label. Google classifies per message and is inconsistent: in a reported thread of three near-identical fly.io deploy-failure emails, the second and third carried `CATEGORY_PERSONAL` but the first only had `CATEGORY_UPDATES` — so it rendered as a white card sandwiched between two dark-themed messages.

## Root cause

_not recorded_

## Fix

Promote the label per sender across the thread: once any message from a sender in the thread is labeled `CATEGORY_PERSONAL`, every message from that sender is treated as personal.

- `EmailContext` exposes `messages.personalSenders`, a memo over the thread's messages collecting lowercased sender emails that have at least one `CATEGORY_PERSONAL`-labeled message.
- `MessageContainer` passes it into `EmailMessageBody`, whose `isPersonal` now also checks set membership alongside the existing self-sent and per-message-label checks.

Promotion comes only from the label, never from a message being self-sent, so the user's own replies in a thread don't change how other senders' messages render.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
