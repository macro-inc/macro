---
pr: 12050
title: "fix(email): backfill attachment flags in short batches over the table"
date: 2026-11-24
area: "email"
crates:
  - "email_db_client"
  - "email_service"
paths:
  - ".sqlx/query-1ffdd5a05ae06d89a30ddde37687125959411d52d64ede1bc1b7aec925a19007.json"
  - ".sqlx/query-2e4d3cfa2b24631e076d477e63cf8069d3482be5ffc3ad82951d97cea01c4d1c.json"
  - ".sqlx/query-a1ea666c66f6c9639bc9498c2a5077c4232b2ee142e13cc489c1450db550ccd0.json"
  - ".sqlx/query-e447665ae7d6c748b4caad74ee312fa6b3e5f13694a2a5ed59b64a23a53ce26b.json"
  - "crates/email_db_client/AGENTS.md"
  - "crates/email_db_client/src/threads/update.rs"
  - "crates/email_db_client/src/threads/update/test.rs"
  - "services/email_service/src/bin/backfill_attachment_flags/backfill_attachment_flags.rs"
  - "services/email_service/src/bin/backfill_attachment_flags/config.rs"
  - "services/email_service/src/bin/backfill_attachment_flags/process.rs"
severity: user-facing
source: backfilled
---

# fix(email): backfill attachment flags in short batches over the table

[#12050](https://github.com/macro-inc/macro/pull/12050), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

`backfill_attachment_flags` sets the PDF, image and document flags on email threads stored before the flags existed. It ran one `UPDATE … FROM (messages JOIN attachments GROUP BY thread)` per mailbox. For a large mailbox the planner hash-joins the mailbox's messages against a sequential scan of the whole `email_attachments` table, so a run reads that table once per large mailbox, and each statement holds row locks on every thread it flags until the mailbox is done. That is fine for a small database and not for a large one: thousands of mailboxes, the biggest with over a million threads.

## Fix

**A pass in heap order.** Without `MACRO_IDS`, the tool walks `email_attachments` by heap block (`ctid` ranges, a TID Range Scan, Postgres 14+). A batch of blocks (50 by default) reads its rows with an attachment of one of the three kinds, looks each message's thread up by primary key, and sets the flags the thread is missing. The table is read once, in order, whatever the number of mailboxes.

**Short transactions.** Each batch is its own transaction with `statement_timeout = 30s` and `lock_timeout = 2s`, and it locks the threads it flags with `FOR NO KEY UPDATE SKIP LOCKED`: a thread mail sync is writing is skipped and counted instead of waited on, and a second run picks it up. A batch that hits the statement timeout runs again as two halves, down to one block; other failures (lock timeout, a dropped connection) are retried a few times with a wait. A short pause separates batches (`PAUSE_MS`, 200 by default).

**Resume.** Progress lines every 20 batches name the block to resume at, and a stop prints it too. They count thread updates and threads skipped as locked per block range, so a thread with attachments in two ranges counts twice; a nonzero skip count means run again. `START_BLOCK` resumes there. Since the tool only ever sets flags, running a range twice is harmless.

**Canary.** `MACRO_IDS` keeps the per-mailbox path, for trying a run on a small mailbox first. It counts up to 20,000 of the mailbox's threads first and refuses a larger mailbox, pointing at the block pass, and its statement runs under the same lock timeout and a five-minute statement timeout, so it never holds a large mailbox's thread locks for minutes.

**Settings.** The optional settings are read with `maybe_env_vars!`, so an unset one no longer logs an error.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
