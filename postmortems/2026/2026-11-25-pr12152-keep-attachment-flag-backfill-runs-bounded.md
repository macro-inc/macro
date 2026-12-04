---
pr: 12152
title: "fix(email): keep attachment flag backfill runs bounded"
date: 2026-11-25
area: "email"
crates:
  - "email_db_client"
  - "email_service"
paths:
  - ".sqlx/query-26e9fb147290f2cd17d2ae85600509f6771ca28699674019f507b363a664587e.json"
  - ".sqlx/query-acb961f5b1be06bf56dfee3f540b2983c6307fa9f2bdcd7c7ef7d2b2284d120e.json"
  - "crates/email_db_client/src/threads/update.rs"
  - "services/email_service/src/bin/backfill_attachment_flags/config.rs"
  - "services/email_service/src/bin/backfill_attachment_flags/process.rs"
severity: user-facing
source: backfilled
---

# fix(email): keep attachment flag backfill runs bounded

[#12152](https://github.com/macro-inc/macro/pull/12152), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

`backfill_attachment_flags` has two paths. The block pass walks `email_attachments` in heap order. The per-mailbox path (`MACRO_IDS`) flags one mailbox per statement. Two problems:

- **The per-mailbox path read the whole table.** It joined a mailbox's messages to `email_attachments` directly. The planner sizes a mailbox at the table's average messages per link, so on a large table it planned a hash join over a sequential scan of `email_attachments`. One small mailbox cost a full pass over the table, which the block pass exists to avoid.
- **A block pass could not stop on its own.** A run limited to its first slice relied on the operator stopping the process by signal. A background process can ignore that signal, and the run then goes on past the slice.

## Fix

- **Per-mailbox UPDATE.** It now drives from the mailbox's messages, behind an `OFFSET 0` fence so the planner can't flatten them into a join. A `LATERAL` subquery aggregates each message's attachments through `idx_email_attachments_message_id`. The plan is a lookup per message whatever the row estimate. The thread-count cap and the timeouts are unchanged.
- **`END_BLOCK`.** It bounds the block pass. The walk stops before that block, then prints the `START_BLOCK` to continue from. The util refuses `END_BLOCK` when it is not after `START_BLOCK`, and together with `MACRO_IDS`.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
