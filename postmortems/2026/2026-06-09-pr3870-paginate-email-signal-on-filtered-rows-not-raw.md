---
pr: 3870
title: "fix(email): paginate email signal on filtered rows, not raw recency"
date: 2026-06-09
area: "email"
crates: []
paths:
  - "rust/cloud-storage/email/fixtures/email_importance_pagination.sql"
  - "rust/cloud-storage/email/src/outbound/email_pg_repo/dynamic/filters.rs"
  - "rust/cloud-storage/email/src/outbound/email_pg_repo/dynamic/query.rs"
  - "rust/cloud-storage/email/src/outbound/email_pg_repo/test/importance_pagination.rs"
  - "rust/cloud-storage/email/src/outbound/email_pg_repo/test/mod.rs"
  - "rust/cloud-storage/models_pagination/src/cursor.rs"
  - "rust/cloud-storage/soup/src/domain/service.rs"
severity: user-facing
source: enriched
---

# fix(email): paginate email signal on filtered rows, not raw recency

[#3870](https://github.com/macro-inc/macro/pull/3870), merged 2026-06-09.

## Symptom

Signal email pages could underfill and still return a cursor.

## Root cause

In `email_pg_repo/dynamic/query.rs`, the candidate limit ran before the lateral join applied importance and view filters. The list service forced a cursor even for short pages.

## Fix

Push those message filters into candidate selection so the limit counts eligible threads. Remove `ensure_cursor` so a short page can terminate pagination.

## How it was found

A Signal request against development data returned 16 items and a cursor before the change.

## Prevention

Add a fixture and `test_importance_inbox_pagination_fills_page_and_advances_cursor` in `email_pg_repo/test/importance_pagination.rs`.

## Prior art

- [#2360](https://github.com/macro-inc/macro/pull/2360): Earlier fix in the same email pagination path.
