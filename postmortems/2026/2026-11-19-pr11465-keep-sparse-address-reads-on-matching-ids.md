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
source: enriched
---

# fix(email): keep sparse address reads on matching IDs

[#11465](https://github.com/macro-inc/macro/pull/11465), merged 2026-11-19.

## Symptom

Exact-address email queries could scan millions of messages or threads even with very few matches.

## Root cause

The all-role recipient probe and sparse personal mailbox page allowed generic plans to choose broad joins despite small matching ID sets.

## Fix

Drive the recipient probe from deduplicated contact IDs and use indexed lookups for matching recipients and messages. Fetch the sparse owned page's distinct thread IDs by primary key in `owned_scope.rs`.

## How it was found

Prepared query plans on a large fixture showed a full message scan to join a small recipient set.

## Prevention

Add plan and result regressions in `dynamic/filters/address_queries/test.rs` and `dynamic/query/owned_scope/stream_plan.rs`.

## Prior art

None found.
