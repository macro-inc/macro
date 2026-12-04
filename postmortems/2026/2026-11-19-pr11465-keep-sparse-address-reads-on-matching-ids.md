---
pr: 11465
title: "fix(email): keep sparse address reads on matching IDs"
date: 2026-11-19
area: "email"
crates:
  - "email"
paths:
  - "crates/email/AGENTS.md"
  - "crates/email/src/outbound/email_pg_repo/dynamic/filters/address_queries.rs"
  - "crates/email/src/outbound/email_pg_repo/dynamic/filters/address_queries/test.rs"
  - "crates/email/src/outbound/email_pg_repo/dynamic/query/owned_scope.rs"
  - "crates/email/src/outbound/email_pg_repo/dynamic/query/owned_scope/stream_plan.rs"
severity: user-facing
source: backfilled
---

# fix(email): keep sparse address reads on matching IDs

[#11465](https://github.com/macro-inc/macro/pull/11465), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

A complete-address email filter can scan the whole message table even when its capped probe finds only a small number of matches. On a private PostgreSQL 14 fixture with 8,014,001 messages, the fresh generic plan read every message to join 1,001 matching recipient rows. The personal-mailbox sparse page could also turn matching thread IDs into a scan of a million-thread mailbox. [Task](https://macro.com/app/task/01a1e9c1-83e4-72d7-b1ef-5ea74dedc3f9).

## Fix

- Drive all-role complete-address recipient probes and sparse pages from the already deduplicated contact IDs, fencing each recipient lookup and subsequent message primary-key lookup.
- Fetch the personal-mailbox sparse page's distinct thread IDs by primary key, preserving its mailbox/thread filters, cursor, ordering and preview checks.
- Preserve restricted-role recipient joins, sender branches, larger personal-mailbox probes, dense fallbacks and General SQL. The original role-first or parallel plans matter for rare roles on dense contacts.
- Add two regressions that fail with the original queries. They check fresh/stale custom/generic plans, rows touched, duplicate/missing/foreign IDs, recipient roles and cursor ties.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
