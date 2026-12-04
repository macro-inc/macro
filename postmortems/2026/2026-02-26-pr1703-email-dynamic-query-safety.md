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
source: backfilled
---

# fix(soup): email dynamic query safety

[#1703](https://github.com/macro-inc/macro/pull/1703), merged 2026-02-26.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Bind params for requests.

Refactor dynamic.rs into different files

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `rust/cloud-storage/email/src/outbound/email_pg_repo/dynamic/tests.rs`

## Prior art

_not recorded_
