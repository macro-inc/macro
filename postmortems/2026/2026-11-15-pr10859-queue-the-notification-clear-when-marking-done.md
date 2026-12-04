---
pr: 10859
title: "fix(desktop): queue the notification clear when marking done offline"
date: 2026-11-15
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/actions/graphql-done-operation.test.ts"
  - "apps/web/src/features/next-soup/actions/graphql-done-operation.ts"
  - "apps/web/src/features/next-soup/actions/make-mark-done-action.ts"
  - "apps/web/src/lib/i18n/locales/en/entity-actions.ts"
severity: user-facing
source: backfilled
---

# fix(desktop): queue the notification clear when marking done offline

[#10859](https://github.com/macro-inc/macro/pull/10859), merged 2026-11-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

When you marked an email thread done while offline, the archive was queued and sent after reconnect, but the entity-wide notification clear (`UpdateNotificationsForEntity`) needs a live server answer, so it failed and was never retried. Now, when the server can't be reached, the notifications the client knows about are marked done through the ID-scoped `UpdateNotifications` write. That write goes through the durable mutation queue and is sent again on reconnect, and Undo reverses the same IDs. When every row was marked done and only the notification clear failed, the toast now says the notifications couldn't be cleared, replacing "1 of 1 … Some changes could not be saved."

Fixes https://github.com/macro-inc/macro/issues/10857

Online behavior doesn't change: the entity write still runs first and still records the exact server IDs for Undo. A server refusal still fails as before. One known limit offline: the IDs written are the ones in the local cache, so a notification already marked done on another device can reopen if you press Undo.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/actions/graphql-done-operation.test.ts`

## Prior art

_not recorded_
