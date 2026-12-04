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
source: backfilled
---

# fix(crm): repair copied Sales pipeline column positions

[#7759](https://github.com/macro-inc/macro/pull/7759), merged 2026-10-08.

## Symptom

_not recorded_

## Root cause

Opening a copied Sales pipeline returns 500 in dev. The Sales copy migration from #7454 stored the Company, Stage, and Owner column positions as `'20'`, `'40'`, and `'60'`. A position must be a fractional index key, which is lowercase hex that always ends in `80`. Those three values lack the `80`, so every read of the pipeline table fails to parse them.

## Fix

- `20261007223904_repair_sales_column_positions.sql` appends `80` to the three values in CRM pipeline tables. The keys become `2080`, `4080`, and `6080`, which still sort before Revenue at `80`. Its header comment explains the key format and which rows the copy wrote.
- `copied_pipelines_open_in_order_and_other_databases_are_untouched` reads a copied pipeline through `DatabaseStorageService::storage_tables`, the call behind `GET /crm/pipelines/{id}/table`. It also places a column at `'20'` in a database outside any pipeline and checks that the column keeps `'20'`.

## How it was found

_not recorded_

## Prevention

- `cargo test -p crm --test sales_backfill` fails on each test commit and passes once its fix lands. The first test commit fails with `Repo(Position(NotAKey("20")))`. The second fails because the unscoped repair turned the outside column into `2080`. At the tip, 6 of 6 pass, and `--test pipelines` passes 9 of 9.
- A throwaway test drove the real router on the scoped repair. `GET /crm/pipelines/{id}/table` returned 500 after the copy and 200 after the repair, with the columns in copied order. `GET` and `POST /rows` returned 200.
- Datadog shows 76 errors with `Position(NotAKey("20"))` in the last seven days. All are in dev, on that route, and after #7454 merged. No other route or environment reports a bad key.


<div><a href="https://cursor.com/agents/bc-8fc6fe7a-4ca3-4af8-b312-f1c43c4f2bcf?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-8fc6fe7a-4ca3-4af8-b312-f1c43c4f2bcf&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
