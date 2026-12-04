---
pr: 7479
title: "fix(email): insert contacts in key order so concurrent syncs cannot deadlock"
date: 2026-10-06
area: "email"
crates:
  - "email"
  - "email_db_client"
paths:
  - "crates/email/src/outbound/email_pg_repo/contact.rs"
  - "crates/email_db_client/src/contacts/upsert_message.rs"
  - "crates/email_db_client/src/contacts/upsert_message/tests.rs"
severity: user-facing
source: enriched
---

# fix(email): insert contacts in key order so concurrent syncs cannot deadlock

[#7479](https://github.com/macro-inc/macro/pull/7479), merged 2026-10-06.

## Symptom

Concurrent email synchronization could deadlock when batches inserted overlapping contacts.

## Root cause

`insert_new_contacts` took unique keys in array order, while the input came from a map with randomized iteration. Concurrent batches could lock the same keys in opposite order.

## Fix

`crates/email_db_client/src/contacts/upsert_message.rs` sorts inserts by inbox and address and name updates by contact ID. `crates/email/src/outbound/email_pg_repo/contact.rs` uses ordered addresses and sorts name updates by ID.

## How it was found

Database metrics and error spans attributed 489 of 507 primary database deadlocks in seven days to `insert_new_contacts`.

## Prevention

`crates/email_db_client/src/contacts/upsert_message/tests.rs` adds a concurrent overlapping-insert test.

## Prior art

None found.
