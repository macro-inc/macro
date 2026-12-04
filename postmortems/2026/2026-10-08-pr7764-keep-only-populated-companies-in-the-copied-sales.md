---
pr: 7764
title: "fix(crm): keep only populated companies in the copied Sales pipeline"
date: 2026-10-08
area: "crm"
crates:
  - "macro_db_client"
paths:
  - "crates/macro_db_client/migrations/20261008034542_restrict_legacy_sales_to_populated_rows.sql"
severity: user-facing
source: enriched
---

# fix(crm): keep only populated companies in the copied Sales pipeline

[#7764](https://github.com/macro-inc/macro/pull/7764), merged 2026-10-08.

## Symptom

The copied Sales pipeline contained companies with no populated sales fields.

## Root cause

The one-time Sales copy had imported every visible CRM company into the new pipeline.

## Fix

Add `20261008034542_restrict_legacy_sales_to_populated_rows.sql` to remove empty rows from the imported pipelines identified by the original migration timestamp. Retain later rows, board placements, and rows with populated cells, then journal the deletions and advance table versions.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#7454](https://github.com/macro-inc/macro/pull/7454): Introduced the one-time Sales copy that included unpopulated companies.
