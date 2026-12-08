---
pr: 1398
title: "fix(email): Escape escapes email block"
date: 2026-02-06
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/Email.tsx"
  - "js/app/packages/block-email/component/EmailContext.tsx"
  - "js/app/packages/block-email/component/MessageList.tsx"
severity: user-facing
source: enriched
---

# fix(email): Escape escapes email block

[#1398](https://github.com/macro-inc/macro/pull/1398), merged 2026-02-06.

## Symptom

Pressing Escape on the newest message could collapse it and leave focus in the email block.

## Root cause

The Escape handler in `Email.tsx` collapsed any focused expanded message without checking its position in the thread.

## Fix

Only consume Escape for collapsing an expanded message when it is not last. Keep explicit expansion state in `EmailContext.tsx` and apply the last-message and new-message expansion defaults in `MessageList.tsx`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1380](https://github.com/macro-inc/macro/pull/1380): Earlier fix involving collapse behavior for the last email in a thread.
