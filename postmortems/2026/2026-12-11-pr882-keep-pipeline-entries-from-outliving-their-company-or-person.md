---
pr: 882
title: "fix(crm): keep pipeline entries from outliving their company or person"
date: 2026-12-11
area: "crm"
crates:
  - "crm_core"
  - "crm_outbound"
  - "macro_db_client"
  - "backend_integration_tests"
paths:
  - ".sqlx/query-4d051e615b1e14d53b298eb0d4689f579b8f5b37ddd11ec4291ced48c4cfea20.json"
  - ".sqlx/query-f8785421f910a18c3ec837b02ac1192bcc0251e198ac284f8326a94dcb3934c7.json"
  - "crates/databases/crm/core/src/pipelines.rs"
  - "crates/databases/crm/core/src/pipelines/activity.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/orphaned_pipeline_entries.rs"
  - "crates/databases/crm/outbound/src/companies_repo/test/trash_purge.rs"
  - "crates/databases/crm/outbound/src/pipelines.rs"
  - "crates/macro_db/macro_db_client/migrations/20261211063519_remove_orphaned_crm_pipeline_entries.sql"
  - "crates/testing/backend_integration_tests/tests/crm/pipelines/activity.rs"
  - "crates/testing/backend_integration_tests/tests/crm/pipelines/requirements.rs"
  - "postmortems/2026/2026-12-11-pr882-keep-pipeline-entries-from-outliving-their-company-or-person.md"
severity: user-facing
source: written
---

# fix(crm): keep pipeline entries from outliving their company or person

[#882](https://github.com/macro-inc/macro-internal/pull/882).

## Symptom

Pipelines listed entries whose company or person no longer existed. The row showed "Unknown company" or "Unknown contact", counted in its board lane, exported with an empty record column, and reached agents as a bare id.

## Root cause

A pipeline entry is a database row whose primary cell names the record; nothing ties the row to the record. Until the cleanups learned to keep worked-on records, a mailbox cleanup deleted every company and person only the disconnected mailbox had found, whether or not an entry named it, and left the entries behind. That included entries the legacy sales copy made for companies such a cleanup removed later. One race remained after that fix: a pipeline row write checks that each record it names exists before its transaction and never locks it, so a cleanup that has already read the record as unreferenced can still delete it after the entry commits.

## Fix

Row writes lock the records they name `FOR KEY SHARE`, in id order, before the pipeline row (the order a merge takes), and are refused once one is gone. Cleanups lock records `FOR UPDATE` before their final read, so either the cleanup sees the entry or the write finds the record gone. A data migration removes the existing entries whose records are gone for good (no row, no Trash copy, not a merged id), the way a row delete does, one pipeline per transaction under the Trash purge's locks.

## How it was found

An audit of production pipelines for entries naming records with no row, no Trash copy and no merge, followed by tracing each batch of them to the write that created it and the cleanup that deleted its record.

## Prevention

`crates/databases/crm/outbound/src/companies_repo/test/orphaned_pipeline_entries.rs`: a write holds the records it names and is refused once one is gone; an entry added while the per-correspondent cleanup deletes its company is refused rather than left behind (both fail without the lock); the migration removes only entries whose record is gone for good, journals the deletes, and skips a pipeline held past its retries.

## Prior art

- [#859](https://github.com/macro-inc/macro-internal/pull/859): the Trash purge takes a purged record's pipeline entries; the delete path and locks this migration copies.
- [#809](https://github.com/macro-inc/macro-internal/pull/809): deleting a company or person goes through the CRM Trash, so a deletion keeps a copy and its entries wait for the purge.
- [#13309](https://github.com/macro-inc/macro/pull/13309) and [#13404](https://github.com/macro-inc/macro/pull/13404): mailbox cleanups keep records a pipeline names; most of these entries were left by cleanups that ran before them, and they still read without locking against a write in flight.
- [#12712](https://github.com/macro-inc/macro/pull/12712): a merge refiles what names a merged record, locking records before the pipelines that hold their entries, the order this fix follows.
