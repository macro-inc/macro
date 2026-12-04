---
pr: 5073
title: "fix(email): scope contact lookup to link_id in link_has_any_message_with"
date: 2026-07-22
area: "email"
crates:
  - "email_db_client"
paths:
  - ".sqlx/query-8836199bec1d69563bff190098f2e2a3aa14d1d50a9fc9befcadd70c2341e192.json"
  - ".sqlx/query-896b6aa18d1cbdf28df4b24758813d0327649d0b807a60928142de0d6a2ce5e8.json"
  - "crates/email_db_client/src/contacts/get.rs"
severity: user-facing
source: enriched
---

# fix(email): scope contact lookup to link_id in link_has_any_message_with

[#5073](https://github.com/macro-inc/macro/pull/5073), merged 2026-07-22.

## Symptom

Email relationship checks performed slow, repeated scans of the contacts table.

## Root cause

In `contacts/get.rs`, `link_has_any_message_with` filtered by lowercased address without constraining the leading `link_id` column of the matching index.

## Fix

Add the link predicate to both `EXISTS` branches. The contact lookups can use the compound index and remain scoped to the current inbox.

## How it was found

Database Performance Insights showed buffer I/O and mapping waits. An execution plan showed the contacts scan.

## Prevention

No new regression test added.

## Prior art

None found.
