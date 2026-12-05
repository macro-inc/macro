---
pr: 14058
title: "fix(agent-git): leave out a brain migration row it can't read, not the list"
date: 2026-12-05
area: "agent-git"
crates:
  - "agent_git"
paths:
  - "crates/agent_git/src/outbound/pg_repo_repository.rs"
  - "crates/agent_git/tests/brain_migrations.rs"
  - "postmortems/2026/2026-12-05-pr14058-leave-out-a-brain-migration-row-it-can-t-read-not-the-list.md"
severity: user-facing
source: written
---

# fix(agent-git): leave out a brain migration row it can't read, not the list

[#14058](https://github.com/macro-inc/macro/pull/14058), merged 2026-12-05.

## Symptom

One `teammate_repo_migration` row this build could not read failed a teammate's whole brain migration status list and every index pass after its pushes.

## Root cause

`PgRepoRepository::migrations` mapped rows through `MigrationStatus::from_str` and `stored_number` and collected into `Result<Vec<_>, _>`, so the first unreadable row became the list's error. A status added by a newer build during a rolling deploy is exactly such a row.

## Fix

Rows are decoded one at a time; an unreadable one is skipped with a structured `warn!` (table, migration id, value). The next index pass sees it as unindexed and re-reads its record from git, rewriting it only if this build can parse the record.

## How it was found

Code reading during an audit of string-typed database states.

## Prevention

`a_stored_row_with_an_unknown_status_is_left_out_not_the_list` stores an unknown status and asserts the good row still comes back.

## Prior art

- [#9726](https://github.com/macro-inc/macro/pull/9726): skip and retire malformed connection rows on read, the same per-row skip.
- [#3426](https://github.com/macro-inc/macro/pull/3426): skip rows with unknown file types in the documents backfill.
- [#12488](https://github.com/macro-inc/macro/pull/12488): a skipped record gets a `warn!`, never a silent drop.
