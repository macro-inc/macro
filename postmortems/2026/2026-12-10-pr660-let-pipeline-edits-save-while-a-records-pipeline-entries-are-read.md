---
pr: 660
title: "fix(crm): let pipeline edits save while a record's pipeline entries are read"
date: 2026-12-10
area: "crm"
crates:
  - "crm_core"
  - "crm_outbound"
  - "crm_inbound"
  - "graphql_crm"
  - "backend_integration_tests"
paths:
  - "crates/databases/crm/core/src/pipelines.rs"
  - "crates/databases/crm/inbound/src/toolset/pipelines.rs"
  - "crates/databases/crm/outbound/src/pipelines.rs"
  - "crates/graphql/graphql_crm/src/lib.rs"
  - "crates/graphql/graphql_crm/src/test.rs"
  - "crates/testing/backend_integration_tests/tests/crm/pipelines/activity.rs"
  - "crates/testing/backend_integration_tests/tests/crm/pipelines/entries.rs"
  - "crates/testing/backend_integration_tests/tests/crm/pipelines/held_reads.rs"
  - "postmortems/2026/2026-12-10-pr660-let-pipeline-edits-save-while-a-records-pipeline-entries-are-read.md"
severity: user-facing
source: written
---

# fix(crm): let pipeline edits save while a record's pipeline entries are read

[#660](https://github.com/macro-inc/macro-internal/pull/660).

## Symptom

Editing a pipeline could still fail with "This table is busy. Try again in a moment." while a read across several pipelines was slow: a record page's Pipelines card, a CSV export, a record import, or the agent's find pipeline entries tool.

## Root cause

Those reads list a record's entries through `entries()`, which took the share lock of every pipeline holding one (`lock_live_many`) and held it until the entries' schemas and cells were read. An edit in any of those pipelines takes the same row's write lock and waits at most 5 s for it, so a slow read failed it as busy. #639 stopped single-pipeline reads from holding the lock and left this path out, because it reads several tables at once.

## Fix

`entries()` takes the locks only to wait out a write in progress and to read the pipelines still live, then releases them and reads. Each pipeline's table version is read before and after the read; a pipeline whose table moved is read again on its own, and the read fails as a version conflict when a table keeps moving through three tries, as single-pipeline reads do since #639. A table gone during the read drops that pipeline's entries. A company pipeline still missing its activity column is re-read after the versions are taken, so a concurrent upgrade is picked up on the next try. The versions come from one query over all the tables, the same query the database service already runs. The Pipelines card's GraphQL loader answers the new conflict as `CONFLICT` instead of an internal error, and the agent tool's conflict message no longer assumes a write.

## How it was found

While making #639, the cross-pipeline read was the one path still taking the lock through its read.

## Prevention

`held_reads.rs` holds a record's entries read open across two pipelines while an edit to one of them saves; it fails on main with `Crm(Contended)`, and checks that only the edited pipeline is read again. Further tests cover entries a teammate keeps moving (a conflict after three reads while every edit saves) and an activity column added by another read during the entries read (shown read-only).

## Prior art

- #639 (let pipeline edits save while reads of the pipeline are out): the same fix for single-pipeline reads; this reuses its version check and tests.
- #10829 (start the pipelines card from the record's references): added `entries()` and `lock_live_many`, holding the guard so no pipeline was trashed or written during the read.
- #14950 (reject read-only fields in pipeline stage requirements): the re-read for a concurrent activity-column upgrade, done here in each try after the versions are taken.
- #14755 (report busy pipeline view saves as retryable): introduced the busy answer to a contended write lock.
- #14730 (sort company pipelines by last interaction): the activity projection, still built once after the versioned read.
- #10214 (stop CRM backfill from piling up on a domain lock) and #12823 (stop cancelled requests leaking database pool connections): slow work under a lock or a held connection stalls others.
