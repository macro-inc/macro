---
pr: 13297
title: "fix(email): keep same-second messages in a thread in stored order"
date: 2026-12-03
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-thread/core/thread-messages.test.ts"
  - "apps/web/src/features/email-thread/core/thread-messages.ts"
  - "apps/web/src/features/email-thread/primitives/email-thread-state.test.ts"
  - "apps/web/src/features/email-thread/primitives/thread-navigation.test.ts"
severity: user-facing
source: backfilled
---

# fix(email): keep same-second messages in a thread in stored order

[#13297](https://github.com/macro-inc/macro/pull/13297), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Messages in an open thread are sorted by their provider time, which can have whole-second precision. Messages from the same second compared equal and kept the order of the server's pages, which puts the later-stored message first, and a draft with only a sent time compared inconsistently with received mail, so the order depended on how the messages arrived. The thread now sorts by the same time the server pages by, then by id (storage order), so same-second messages keep one order whatever order they arrive in, and it agrees with the server's pages. Storage order is the order Macro fetched the messages, which is not always conversation order (same-second messages fetched in one batch can still show a reply above its parent); ordering by reply headers is left out. Test fixtures that relied on input order for equal times now give each message its own time.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-thread/core/thread-messages.test.ts`
- `apps/web/src/features/email-thread/primitives/email-thread-state.test.ts`
- `apps/web/src/features/email-thread/primitives/thread-navigation.test.ts`

## Prior art

_not recorded_
