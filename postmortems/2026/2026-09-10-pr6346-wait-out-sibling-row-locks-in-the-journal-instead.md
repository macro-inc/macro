---
pr: 6346
title: "fix(cursor): wait out sibling row locks in the journal instead of fencing"
date: 2026-09-10
area: "cursor"
crates:
  - "cursor_cloud_agents"
paths:
  - ".sqlx/query-9e595b74206ab19e5d5fe85e7e730254799266365a092d62e246c0eddf6a63ab.json"
  - "crates/cursor_cloud_agents/src/api.rs"
  - "crates/cursor_cloud_agents/src/domain/service.rs"
  - "crates/cursor_cloud_agents/src/outbound/postgres_journal.rs"
severity: user-facing
source: backfilled
---

# fix(cursor): wait out sibling row locks in the journal instead of fencing

[#6346](https://github.com/macro-inc/macro/pull/6346), merged 2026-09-10.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Plain blocking `FOR UPDATE` again. The fence comparison after acquiring the lock is the takeover check; it still fires promptly because a superseding claim is a single-statement transaction that commits in milliseconds, after which the blocked select re-reads the row and sees the new fence. Every legitimate holder of this row (fenced log write, claim, status/name update) is one short transaction, so there is no long wait to bound. The `.sqlx` entry for the pre-#6327 query is restored as it was.

## How it was found

_not recorded_

## Prevention

`cargo test -p cursor_cloud_agents` (123 passed), clippy on the crate with `--all-targets`, `just check`, `cargo fmt --all -- --check`, `cargo x deps --check`, `cargo x kafka-topics --check`. No new tests, per review.

## Prior art

_not recorded_
