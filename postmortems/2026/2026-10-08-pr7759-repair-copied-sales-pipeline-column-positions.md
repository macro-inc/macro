---
pr: 7759
title: "fix(crm): repair copied Sales pipeline column positions"
date: 2026-10-08
area: "crm"
crates:
  - "crm"
  - "macro_db_client"
paths:
  - "crates/crm/tests/sales_backfill.rs"
  - "crates/macro_db_client/migrations/20261007223904_repair_sales_column_positions.sql"
severity: user-facing
source: enriched
---

# fix(crm): repair copied Sales pipeline column positions

[#7759](https://github.com/macro-inc/macro/pull/7759), merged 2026-10-08.

## Symptom

Opening a copied Sales pipeline returned 500.

## Root cause

The copy migration stored three column positions without the `80` suffix required by the fractional index parser.

## Fix

Repair the affected position values in `20261007223904_repair_sales_column_positions.sql`. Appending `80` makes those values parseable while preserving their ordering.

## How it was found

The PR body records reproducing the error in dev.

## Prevention

`sales_backfill.rs` adds `copied_pipelines_open_in_order_and_other_databases_are_untouched`.

## Prior art

- [#7454](https://github.com/macro-inc/macro/pull/7454): wrote the copied pipeline column positions repaired by this migration.
