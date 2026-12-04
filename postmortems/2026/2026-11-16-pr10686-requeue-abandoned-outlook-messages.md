---
pr: 10686
title: "fix(email): requeue abandoned Outlook messages"
date: 2026-11-16
area: "email"
crates:
  - "macro_db_client"
paths:
  - "crates/macro_db_client/migrations/20261113112204_revive_abandoned_outlook_messages.down.sql"
  - "crates/macro_db_client/migrations/20261113112204_revive_abandoned_outlook_messages.up.sql"
severity: user-facing
source: backfilled
---

# fix(email): requeue abandoned Outlook messages

[#10686](https://github.com/macro-inc/macro/pull/10686), merged 2026-11-16.

## Symptom

_not recorded_

## Root cause

Outlook messages with a sender or recipient that has no address failed to decode. After three tries they were abandoned: the row stays queued at `available_at = 'infinity'`, and claims never reach it. #10685 decodes these messages. But an abandoned row is only retried when its message changes again at Microsoft, when its mailbox is resynced or when it is reconnected. Most of these messages would never come back on their own.

Abandoned rows don't record why they were abandoned. So this requeues every abandoned Outlook row, not only the decode failures. A row that still fails (a 403 on that message, for example) costs its usual three tries and is then abandoned again.

## Fix

One statement sets `available_at = now()` on Outlook reconciliation rows parked at `'infinity'` for their link's current sync generation. The sync workers then claim them like any other queued message, after live work. Rows of an older generation stay as they are, because nothing claims them.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
