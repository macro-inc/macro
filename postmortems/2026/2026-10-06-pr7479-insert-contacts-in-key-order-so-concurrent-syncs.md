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
source: backfilled
---

# fix(email): insert contacts in key order so concurrent syncs cannot deadlock

[#7479](https://github.com/macro-inc/macro/pull/7479), merged 2026-10-06.

## Symptom

- The killed inserts waited 4,611 s in total before Postgres cancelled them (measured, APM). `pg_stat_statements` does not record failed statements, so this time is missing from DBM.
- The surviving insert, `6cdf1f094c004165`, averages 6.11 ms over 953k calls, or 5,827 s a week (measured). Uncontended, the same insert takes under 1 ms locally. The prod average also includes lock waits and GIN pending-list flushes on `idx_email_contacts_email_address_trgm`. That index has had 0 scans, and dropping it is a separate change.

## Root cause

_not recorded_

## Fix

`insert_new_contacts` caused 489 of the 507 deadlocks on the prod primary in the last 7 days (measured: Datadog `postgresql.deadlocks.count` for the total, APM error spans for the insert).

A message's new contacts are written with one multi-row statement:

```sql
INSERT INTO email_contacts (id, link_id, email_address, name)
SELECT * FROM unnest($1::uuid[], $2::uuid[], $3::text[], $4::text[])
ON CONFLICT (link_id, email_address) DO NOTHING
```

Rows claim their `(link_id, email_address)` keys in array order. The array comes from iterating a `HashMap`, and Rust randomizes that order per map. Two messages of the same link that share new addresses can claim them in opposite orders. For example, backfill processes the messages of one thread in parallel. Each statement then waits on a key the other already claimed, and Postgres kills one of them after `deadlock_timeout`.

## How it was found

_not recorded_

## Prevention

- New test `insert_new_contacts_overlapping_batches_do_not_deadlock`. An uncommitted insert of a shared address parks two batches mid-statement, in opposite orders, then rolls back. Without the fix the test fails with `deadlock detected`. With the fix it passes.
- `cargo test -p email_db_client --lib contacts`: 37 passed.
- `cargo test -p email --features outbound --lib email_pg_repo`: 401 passed.
- `just check` passes.


<div><a href="https://cursor.com/agents/bc-c864c069-f57a-4999-acc8-6d4e4e6de837?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-c864c069-f57a-4999-acc8-6d4e4e6de837&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
