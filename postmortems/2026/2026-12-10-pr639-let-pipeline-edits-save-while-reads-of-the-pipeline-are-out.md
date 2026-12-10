---
pr: 639
title: "fix(crm): let pipeline edits save while reads of the pipeline are out"
date: 2026-12-10
area: "crm"
crates:
  - "crm_core"
  - "crm_outbound"
  - "databases_core"
  - "backend_integration_tests"
paths:
  - ".sqlx/query-176c9fedb95c7dfd1ff80a97c293a0edc718b72efc243e769a82eefb6b98cd6b.json"
  - "crates/databases/crm/core/src/pipelines.rs"
  - "crates/databases/crm/core/src/pipelines/activity.rs"
  - "crates/databases/crm/outbound/src/pipelines.rs"
  - "crates/databases/databases/core/src/storage.rs"
  - "crates/testing/backend_integration_tests/tests/crm/pipelines.rs"
  - "crates/testing/backend_integration_tests/tests/crm/pipelines/activity.rs"
  - "crates/testing/backend_integration_tests/tests/crm/pipelines/held_reads.rs"
  - "postmortems/2026/2026-12-10-pr639-let-pipeline-edits-save-while-reads-of-the-pipeline-are-out.md"
severity: user-facing
source: written
---

# fix(crm): let pipeline edits save while reads of the pipeline are out

[#639](https://github.com/macro-inc/macro-internal/pull/639).

## Symptom

Editing a pipeline cell, such as its Stage, failed with "Could not save Stage. This table is busy. Try again in a moment." while nobody else was editing it. It happened when reads of the same pipeline were slow.

## Root cause

Every read of a pipeline (rows, table, a deal, board positions, stage requirements) took the pipeline row's share lock (`lock_live`, `SELECT … FOR SHARE`) and held it until the read finished, to read the table, its columns and its cells at one version. An edit takes the same row's write lock and waits at most 5 s for it. When reads took longer than that, because the table was large or the pool was busy, an edit queued behind them timed out and was reported as busy. Several reads out at once each held the lock and also needed a second pool connection, which made the reads slower still.

## Fix

Reads take the lock only to wait out a write in progress and to confirm the pipeline is live, then release it and read. Consistency moves from the lock to the table version: a read compares the version before and after, reads again when a write moved it, and fails as a version conflict after three tries, as a read of any database already does. A company pipeline still missing its activity column is re-read after the version is taken, so a concurrent upgrade is picked up on the next try. The rows read projects activity per try and the deal read projects it once after its versioned read.

## How it was found

While investigating #628, dev traces showed pipeline rows reads taking up to 49 s and ops requests up to 35 s in the same window; reading the read path showed each read holding the pipeline's lock until it finished. An integration test that holds reads open then showed an edit failing as busy after the 5 s lock timeout on main.

## Prevention

`held_reads.rs` holds rows, table, deal and board reads open while an edit saves; each test fails on main with `Crm(Contended)`. Further tests cover a read the table keeps moving (it fails as a conflict after three reads while every edit saves), a page whose cursor row is gone (read once), and an activity column added by another reader during the read (shown read-only).

## Prior art

- #628 (keep a pipeline edit until it is saved or shown as failed): the client side of the same symptom; its dev traces pointed at the lock.
- #14755 (report busy pipeline view saves as retryable): introduced the busy (503) answer to a contended write lock that this case produced.
- #14895 (deduplicate busy view errors and restore failed-delete view): how the busy error is shown.
- #278 (sort pipeline records alphabetically by display name): ran the rank lookup on the guard's connection so a read held one connection; with no guard held through the read, that is no longer needed.
- #14730 (sort company pipelines by last interaction): the activity projection and its 15 s budget, now built per try.
- #14950 (reject read-only fields in pipeline stage requirements): the re-read after the lock for a concurrent activity-column upgrade, which each try now does after taking the version.
- #10214 (stop CRM backfill from piling up on a domain lock): the same lesson of not doing slow work under a lock others wait for.
- #12823 (stop cancelled requests leaking database pool connections): pool pressure from requests holding connections.
