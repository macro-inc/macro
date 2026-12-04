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
source: backfilled
---

# fix(crm): keep only populated companies in the copied Sales pipeline

[#7764](https://github.com/macro-inc/macro/pull/7764), merged 2026-10-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The one-time Sales copy (`20261007172435`, #7454) added every visible CRM company to the new Sales pipeline. Only companies with a Stage, Owner, or Revenue value belong there.

This forward migration deletes copied rows with no populated cell besides Company. The original migration has already run, so editing it would change its checksum.

- **Copied pipelines:** identified by `pipeline.created_at = _sqlx_migrations.installed_on` for the copy migration. SQLx writes its ledger row in the copy's transaction, so both values come from the same `now()`. Renamed copies match; user-created pipelines named Sales do not.
- **Empty:** null values, empty selections, and empty strings count as empty. Revenue `0` is a value. Populated values in any other column also keep the row.
- **Kept:** rows added after the copy and rows placed on a board (`database_view_positions`).
- **Clients:** each affected table's version goes up by one, with a `delete` journal entry, so open clients drop the removed rows and stale writes are checked against the change. The inverse is marked `incomplete`, so this change cannot be undone.
- **Unchanged:** CRM companies and their legacy properties. The row-cleanup trigger deletes only the copied cells.

## How it was found

_not recorded_

## Prevention

Ran temporary migrator tests locally against fixture teams: a fresh copy, then edits made after the copy (filled-in revenue, a board placement, a touched-but-empty row, a new blank row, a renamed pipeline, and a user-created Sales pipeline). The tests passed. Removing the board-placement guard made them fail as expected. The tests are not part of this PR.

## Prior art

_not recorded_
