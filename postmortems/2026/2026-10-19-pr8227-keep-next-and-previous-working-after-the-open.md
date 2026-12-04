---
pr: 8227
title: "fix(email): keep next and previous working after the open thread leaves"
date: 2026-10-19
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/components/list/use-list-detail-navigation.ts"
  - "apps/web/src/features/block-email/use-email-list-navigation.test.ts"
  - "apps/web/src/features/block-email/use-email-list-navigation.ts"
  - "apps/web/src/features/email-thread/core/adjacent-email.test.ts"
  - "apps/web/src/features/email-thread/core/adjacent-email.ts"
  - "apps/web/src/features/email-view/use-email-detail-list-navigation.test.ts"
  - "apps/web/src/features/email-view/use-email-detail-list-navigation.ts"
  - "docs/agent-guide/email.md"
  - "docs/agent-guide/notifications.md"
severity: user-facing
source: backfilled
---

# fix(email): keep next and previous working after the open thread leaves

[#8227](https://github.com/macro-inc/macro/pull/8227), merged 2026-10-19.

## Symptom

_not recorded_

## Root cause

Replying from Signal or Noise marks the thread done, which removes its row while the thread stays open. Detail navigation looked the open thread up in the list, found nothing, and disabled `j`/`k` and the previous/next buttons (on phones, the bottom arrows too). Only reminder saves had a workaround. A reply draft also lifts its thread to the top of Signal, so stepping from the thread's new position skipped the threads the user was working through.

## Fix

- `components/list/use-list-detail-navigation.ts` remembers where the open entity was when it was opened, and its neighbours there. Next and previous step from that place even after the entity moves or leaves the list; a load-more row that followed it is still stepped into.
- `email-thread/core/adjacent-email.ts` and the block host's `use-email-list-navigation.ts` do the same for email opened in a document block, and only page the mailbox when a neighbour is listed.
- The reminder-save special case becomes an ordinary `navigate(1, { fallbackDirection: -1 })`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-email/use-email-list-navigation.test.ts`
- `apps/web/src/features/email-thread/core/adjacent-email.test.ts`
- `apps/web/src/features/email-view/use-email-detail-list-navigation.test.ts`

## Prior art

_not recorded_
