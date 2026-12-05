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
source: enriched
---

# fix(email): keep attachment flag backfill runs bounded

[#12152](https://github.com/macro-inc/macro/pull/12152), merged 2026-11-25.

## Symptom

A per-mailbox attachment flag backfill could scan the full attachment table. A heap-block run could continue beyond its intended slice.

## Root cause

The mailbox join could plan a full hash scan, and block runs relied on an external stop signal.

## Fix

Drive indexed attachment aggregation from the selected mailbox's messages in `email_db_client/src/threads/update.rs`. Add an `END_BLOCK` boundary and report the next block for resumption.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#12050](https://github.com/macro-inc/macro/pull/12050): Introduced the block-batched attachment flag backfill.
