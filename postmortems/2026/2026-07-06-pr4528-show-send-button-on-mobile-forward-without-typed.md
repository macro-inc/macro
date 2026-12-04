---
pr: 4528
title: "fix(email): show send button on mobile forward without typed body"
date: 2026-07-06
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
severity: user-facing
source: backfilled
---

# fix(email): show send button on mobile forward without typed body

[#4528](https://github.com/macro-inc/macro/pull/4528), merged 2026-07-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

On mobile, the send button in the thread reply input is hidden until the typed body is non-empty. That's fine for replies, but a forward already carries content: switching to forward sets `withQuotedText: true` and appends the quoted thread (plus the original message's attachments), so requiring the user to type something before send appears is wrong.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
