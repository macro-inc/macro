---
pr: 13756
title: "fix(email): stop re-reading Gmail's labels for ids it no longer lists"
date: 2026-12-04
area: "email"
crates:
  - "email"
  - "email_db_client"
  - "email_service"
  - "gmail_emulator"
  - "email_e2e"
paths:
  - "crates/email/AGENTS.md"
  - "crates/email/src/domain/backfill_jobs/worker.rs"
  - "crates/email/src/domain/backfill_jobs/worker/ports.rs"
  - "crates/email/src/domain/backfill_jobs/worker/test/import_fakes.rs"
  - "crates/email/src/domain/backfill_jobs/worker/test/imports.rs"
  - "crates/email/src/domain/backfill_jobs/worker/threads.rs"
  - "crates/email/src/domain/backfill_jobs/worker/unlisted_labels.rs"
  - "crates/email/src/domain/mailbox/inbox_sync/import_ports.rs"
  - "crates/email/src/domain/mailbox/inbox_sync/stored_catalog.rs"
  - "crates/email/src/domain/mailbox/inbox_sync/test/import_fakes.rs"
  - "crates/email/src/domain/mailbox/inbox_sync/test/labels.rs"
  - "crates/email/src/domain/mailbox/inbox_sync/update_labels.rs"
  - "crates/email_db_client/src/labels/insert.rs"
  - "crates/email_e2e/AGENTS.md"
  - "crates/email_e2e/coverage/checks.tsv"
  - "crates/email_e2e/src/provider_catalog.rs"
  - "crates/email_e2e/tests/sync_ingestion.rs"
  - "crates/gmail_emulator/AGENTS.md"
  - "crates/gmail_emulator/src/lib.rs"
  - "crates/gmail_emulator/src/mailbox.rs"
  - "services/email_service/src/outbound/backfill_jobs/worker/effects.rs"
  - "services/email_service/src/outbound/inbox_lifecycle/inbox_sync/import_effects.rs"
  - "services/email_service/src/util/redis/label_catalog.rs"
severity: internal
source: written
---

# fix(email): stop re-reading Gmail's labels for ids it no longer lists

[#13756](https://github.com/macro-inc/macro/pull/13756), merged 2026-12-04.

## Symptom

Imports of long-used Gmail mailboxes logged a warning for every message carrying an old label id, flooding the email workers' logs. With inbox sync now reading Gmail's catalog only for unknown label ids, every change to such a message would have read the mailbox's whole label list again.

## Root cause

Gmail keeps the ids of some labels deleted long ago on old messages without listing them in `labels.list`, and shows no label for them. Such an id never reaches the stored catalog however often it is read. The label insert warned on each message, and inbox sync's lookup treated the id as new every time.

## Fix

Inbox sync remembers, per mailbox for the catalog window, the ids a fresh read of Gmail's catalog still lacked; a label it hasn't seen is still read. Backfill counts a thread's unlisted ids on its span and logs one INFO line per import; the per-message line is DEBUG. Macro keeps leaving these ids off, as Gmail does.

## How it was found

A read-only look at the production warnings: nearly all came from first imports of a few mailboxes, with ids that the per-push catalog reads never returned over several days.

## Prevention

Two email e2e scenarios, with a new Gmail emulator control (`unlist_label`) that stands in for such ids: an import with them logs no per-message warning and exactly one report, and a message carrying one reads Gmail's labels once per window while a label made in Gmail meanwhile is still read. Each failed with its half of the fix undone.

## Prior art

- [#13731](https://github.com/macro-inc/macro/pull/13731) `postmortems/2026/2026-12-04-pr13731-sync-gmail-pushes-on-the-stored-label-catalog.md`: moved inbox sync to the stored catalog with reads only for unknown ids, which this keeps from repeating for ids Gmail never lists.
