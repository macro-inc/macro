---
pr: 711
title: "fix(crm): load stage requirements while an edit holds the pipeline"
date: 2026-12-10
area: "crm"
crates:
  - "crm_core"
  - "backend_integration_tests"
paths:
  - "crates/databases/crm/core/src/pipelines.rs"
  - "crates/testing/backend_integration_tests/tests/crm/pipelines/requirements.rs"
  - "postmortems/2026/2026-12-10-pr711-load-stage-requirements-while-an-edit-holds-the-pipeline.md"
severity: user-facing
source: written
---

# fix(crm): load stage requirements while an edit holds the pipeline

[#711](https://github.com/macro-inc/macro-internal/pull/711).

## Symptom

Loading a pipeline's stage requirements failed with a server error after exactly 5 s, twice in a few seconds on dev, while the same pipeline was being edited. The pipeline page polls the rules every 5 s.

## Root cause

The read took the pipeline row's share lock (`lock_live`, `FOR SHARE` under a 5 s `lock_timeout`) to wait out a write in progress, then released it and read the rules. Every cell edit holds the same row `FOR NO KEY UPDATE` for its whole write. With the service short of database connections, edits held it for 10 to 23 s, so the read's lock wait was cancelled (SQLSTATE 55P03). The error was reported as a storage failure, which is a 500. Each poll also held a pool connection while it waited.

## Fix

Stage requirements no longer wait on the lock. A rule is replaced in one transaction (delete, insert, commit) and deletes cascade inside the deleting transaction, so one read always sees whole rules. A read overlapping a rule change answers with the rules before it, and the next poll shows the change. The read still refuses a trashed pipeline from the pipeline row it already reads, as rename and share do.

## How it was found

A dev walk of #660 edited two pipelines in a loop while the service's connection pool was exhausted. Two stage-requirements reads failed after 5.0 s, and their traces showed the lock-timeout error on the `FOR SHARE` statement.

## Prevention

`stage_requirements_read_while_an_edit_holds_the_pipeline` holds the pipeline row as an edit does and reads the rules. On main it fails with the same 55P03 storage error after 5 s; it also checks a trashed pipeline still answers not found.

## Prior art

- #639 (let pipeline edits save while reads of the pipeline are out): changed reads, stage requirements included, from holding the lock through the read to waiting on it; this is the other side of the same lock.
- #660 (let pipeline edits save while a record's pipeline entries are read): the same change for entries; its lesson was to check every caller of the lock.
- #14755 (report busy pipeline view saves as retryable): typed the write side's lock timeout as busy (503); reads were left reporting it as a server error.
- #8850 (require fields before entering pipeline stages): introduced the rules and their read under the lock.
- #14950 (reject read-only fields in pipeline stage requirements): the write path's re-read after `lock_write`, unchanged here.
