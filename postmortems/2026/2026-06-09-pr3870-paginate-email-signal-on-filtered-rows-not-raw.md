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
source: backfilled
---

# fix(email): paginate email signal on filtered rows, not raw recency

[#3870](https://github.com/macro-inc/macro/pull/3870), merged 2026-06-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The dynamic email query applied the Importance filter in the CROSS JOIN LATERAL after the candidate LIMIT, so signal pages under-filled while soup's `ensure_cursor` hack still emitted a cursor. This pushes per-message filters (importance, view-level) into the candidate WHERE so the LIMIT counts threads that survive the join, and drops `ensure_cursor` so `len < limit` reliably means last page. Verified against dev data with the signal request (importance + shared-exclude + 2-week window): 16 items + spurious cursor → 25 items + null cursor.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
