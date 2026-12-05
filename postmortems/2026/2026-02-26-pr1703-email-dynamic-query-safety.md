---
pr: 1703
title: "fix(soup): email dynamic query safety"
date: 2026-02-26
area: "soup"
crates: []
paths:
  - "rust/cloud-storage/email/src/outbound/email_pg_repo/dynamic.rs"
  - "rust/cloud-storage/email/src/outbound/email_pg_repo/dynamic/filters.rs"
  - "rust/cloud-storage/email/src/outbound/email_pg_repo/dynamic/mod.rs"
  - "rust/cloud-storage/email/src/outbound/email_pg_repo/dynamic/query.rs"
  - "rust/cloud-storage/email/src/outbound/email_pg_repo/dynamic/tests.rs"
severity: user-facing
source: enriched
---

# fix(soup): email dynamic query safety

[#1703](https://github.com/macro-inc/macro/pull/1703), merged 2026-02-26.

## Symptom

_not recorded_

## Root cause

`build_message_email_filter` in `email_pg_repo/dynamic.rs` interpolated email filter values into SQL.

## Fix

Split the dynamic email query code into modules and represent conditions with `SqlFragment`. Pass request values through bind parameters when adding fragments to `QueryBuilder`.

## How it was found

_not recorded_

## Prevention

Update `email/src/outbound/email_pg_repo/dynamic/tests.rs` for the parameterized query builder.

## Prior art

- [#1654](https://github.com/macro-inc/macro/pull/1654): It changed dynamic email query construction for Soup.
