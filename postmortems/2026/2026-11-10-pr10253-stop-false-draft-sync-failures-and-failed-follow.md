---
pr: 10253
title: "fix(email): stop false draft sync failures and failed follow-up replies"
date: 2026-11-10
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/core/local-draft.ts"
  - "apps/web/src/features/email-compose/primitives/draft-sync-status.test.ts"
  - "apps/web/src/features/email-compose/primitives/draft-sync-status.ts"
  - "apps/web/src/features/email-thread/queries/thread-source.ts"
  - "apps/web/src/lib/graphql-cache/exchange/mutation-queue-runner.ts"
  - "apps/web/src/lib/graphql-cache/exchange/normalized-cache-exchange.test.ts"
  - "apps/web/src/lib/queries/email/draft-queue.test.ts"
  - "apps/web/src/lib/queries/email/draft-queue.ts"
  - "apps/web/src/lib/queries/email/email-send-dispatcher.test.ts"
  - "apps/web/src/lib/queries/email/email-send-dispatcher.ts"
  - "apps/web/src/lib/queries/email/local-draft-entities.ts"
  - "apps/web/src/lib/queries/email/local-draft-store.ts"
  - "apps/web/src/lib/queries/email/local-drafts.test.ts"
  - "apps/web/src/lib/queries/email/local-drafts.ts"
  - "apps/web/src/lib/queries/email/send-intent.ts"
  - "apps/web/src/lib/queries/email/send-queue.ts"
  - "docs/agent-guide/email.md"
  - "docs/architecture/email.md"
severity: user-facing
source: enriched
---

# fix(email): stop false draft sync failures and failed follow-up replies

[#10253](https://github.com/macro-inc/macro/pull/10253), merged 2026-11-10.

## Symptom

Email composers could report a failed save or discard for successful activity. A follow-up reply could also fail while the previous message was still delivering.

## Root cause

The draft UI treated pre-admission `deleting` as failure, and queue recovery could give up after one timeout. Saves superseded by send and replies targeting a still-pending send could also surface errors.

## Fix

Keep the discard request separate until queue admission, and show failure only when it actually fails. Retry transient admission failures and coordinate draft saves and follow-up delivery with the owning send.

## How it was found

A user report and client mutation queue logs identified failures and the transient discard warning.

## Prevention

`draft-sync-status.test.ts`, `local-drafts.test.ts`, `draft-queue.test.ts`, and `email-send-dispatcher.test.ts` exercise draft state and send coordination. `normalized-cache-exchange.test.ts` covers queue recovery.

## Prior art

None found.
