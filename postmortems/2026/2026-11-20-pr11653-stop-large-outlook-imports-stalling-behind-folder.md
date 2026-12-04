---
pr: 11653
title: "fix(email): stop large Outlook imports stalling behind folder polls"
date: 2026-11-20
area: "email"
crates:
  - "email"
  - "email_service"
  - "macro_db_client"
paths:
  - ".sqlx/query-b3f771b0fe95804d21c52f1c0f77f92817210fb48dbf972beae01cbaa2551d57.json"
  - ".sqlx/query-ddcdd7362256147a22a6bdfe630dd7c449ca20b896c7fd7321ab63e0290352c0.json"
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/mailbox.rs"
  - "crates/email/src/domain/mailbox/telemetry.rs"
  - "crates/email/src/outbound/mailbox_pg.rs"
  - "crates/email/src/outbound/mailbox_pg/test.rs"
  - "crates/email/src/outbound/mailbox_pg/test/claim_order.rs"
  - "crates/email/src/outbound/mailbox_pg/test/import_pacing.rs"
  - "crates/email/src/outbound/mailbox_pg/watches.rs"
  - "crates/email/src/outbound/mailbox_pg/watches/test.rs"
  - "crates/macro_db_client/migrations/20261120173819_email_sync_streams_import_round_claim_index.down.sql"
  - "crates/macro_db_client/migrations/20261120173819_email_sync_streams_import_round_claim_index.up.sql"
  - "docs/runbooks/outlook-sync.md"
  - "services/email_service/src/mailbox_sync_worker/test.rs"
severity: user-facing
source: backfilled
---

# fix(email): stop large Outlook imports stalling behind folder polls

[#11653](https://github.com/macro-inc/macro/pull/11653), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

Outlook folder streams wait in one longest-due-first line on the shared sync loops, and polls of every finished folder of every mailbox keep that line a few minutes long. Two things held a large mailbox's import at the back of it:

- A Graph change notification reset `next_run_at` to now on every folder stream of its mailbox, including streams that were already due. Each notification sent them to the back of the line, so a mailbox notified more often than the line moved was not read at all: a busy mailbox's import stopped for long stretches.
- After each page, an import round is due again at once, which puts it behind every finished folder that came due meanwhile. The walk read about two pages per trip through the line (the third is paced at 200 queued messages), and the mailbox's import queue drained in a couple of minutes and then sat empty until the next trip.

Neither was Graph throttling or the Microsoft request gate: the slow mailbox saw no Graph throttles and only one-second gate deferrals.

## Fix

1. `accept_notification` sets `next_run_at = LEAST(next_run_at, now())`: a notification makes a stream due sooner, never later.
2. The mail folder claim (`claim_stream`) reads two one-row candidates: the longest-due import round, ordered as if it came due `IMPORT_ROUND_HEAD_START_SECONDS` (5 minutes) earlier, and the longest-due folder stream. It claims whichever comes first. An import round therefore goes ahead of finished folders that came due less than five minutes before it. A poll overdue by more than that goes first again, ahead of every round that came due after it, so the extra wait a poll can get from imports is bounded by the head start, however many mailboxes import at once. The import-round candidate reads a new partial index, `email_sync_streams_import_round_claim`, so finding it never walks the due finished folders.
3. A round that waits for room in its mailbox's import reads nothing: it is paced, or the Microsoft request gate refuses its page because the mailbox's own message reads hold the import slots. A gate refusal of an import round now waits the 10 s pace interval instead of the gate's one second. In both cases `enumerate_once` goes on to the next due stream, up to `PACED_CLAIMS_PER_TURN` (8). With the head start, a large import's waiting rounds come due again within seconds ahead of the polls; without this they would take the turns other mailboxes' new mail needs. Each such claim still opens its own `outlook.sync.enumerate` span (`paced`, or `deferred` with its gate reason).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
