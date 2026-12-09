---
pr: 2683
title: "fix(email): use unique index on email_contacts upsert lookup"
date: 2026-04-20
area: "email"
crates: []
paths:
  - "rust/cloud-storage/email_db_client/.sqlx/query-cea740c7d7764d20771d15ddd5cf047e9638cfa5d7e07d9885af0592142e5304.json"
  - "rust/cloud-storage/email_db_client/src/contacts/upsert_sync.rs"
severity: user-facing
source: enriched
---

# fix(email): use unique index on email_contacts upsert lookup

[#2683](https://github.com/macro-inc/macro/pull/2683), merged 2026-04-20.

## Symptom

The email contact upsert lookup contributed to a database CPU spike.

## Root cause

`upsert_contacts` wrapped the indexed `email_address` column in `LOWER()`, preventing a direct lookup through the existing composite unique index. Contact writers already normalize the address before insertion.

## Fix

`contacts/upsert_sync.rs` selects the stored address directly and compares `(link_id, email_address)` with the incoming pairs. The predicate can use the existing unique index.

## How it was found

Database Performance Insights identified the query as the leading contributor to a 93% CPU spike.

## Prevention

No new regression test added.

## Prior art

None found.
