---
pr: 11268
title: "fix(email-compose): open a sent new email by its server thread id"
date: 2026-11-18
area: "email-compose"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-compose/compose-adapter.ts"
  - "apps/web/src/features/email-compose/context/compose-capabilities.ts"
  - "apps/web/src/features/email-compose/primitives/durable-send-composer.test.ts"
  - "apps/web/src/features/email-compose/primitives/email-composer.ts"
  - "apps/web/src/features/email-compose/queries/send-progress.test.ts"
  - "apps/web/src/features/email-compose/queries/send-progress.ts"
  - "apps/web/src/lib/queries/email/send-queue.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email-compose): open a sent new email by its server thread id

[#11268](https://github.com/macro-inc/macro/pull/11268), merged 2026-11-18.

## Symptom

Sending a new email before autosave ran could open a not-found thread page.

## Root cause

The composer navigated with its locally minted thread handle before the server or cache had established the corresponding thread ID.

## Fix

`compose-adapter.ts` and the send progress watcher wait for the outbox to provide `resolvedThreadId` when the composer has only an unconfirmed handle. Undo can pause or cancel that navigation.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/email-compose/primitives/durable-send-composer.test.ts` and `queries/send-progress.test.ts` cover confirmed-thread navigation and Undo.

## Prior art

- [#8802](https://github.com/macro-inc/macro/pull/8802): Added tracking for the outcome of a queued send.
- [#8792](https://github.com/macro-inc/macro/pull/8792): Preserved draft identity across reloads and inbox switches.
