---
pr: 7577
title: "fix(database-sql): preserve repeated selected column values"
date: 2026-10-06
area: "database-sql"
crates:
  - "database_sql"
paths:
  - "crates/database_sql/src/engine/test.rs"
  - "crates/database_sql/src/engine/test/projection.rs"
  - "crates/database_sql/src/fold.rs"
severity: user-facing
source: backfilled
---

# fix(database-sql): preserve repeated selected column values

[#7577](https://github.com/macro-inc/macro/pull/7577), merged 2026-10-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Selecting a column more than once currently returns `NULL` after its first occurrence: `SELECT name AS original, name AS copy FROM deals` produces `["Acme", null]`. Preserve each source cell while projecting the result so both aliases receive `"Acme"`.

The regression exercises the public query engine with repeated text and entity columns, checks aliases and row IDs, and confirms that missing cells remain empty. The engine still fetches each source column only once.

Validation on this PR branch:

- `nix develop --command env -u SQLX_OFFLINE cargo test -p database_sql`: 137 passed.
- `nix develop --command just check`: passed.
- Built release WebAssembly and ran it in Chromium: seven fixture-based browser cases passed (six existing read transcripts and the repeated-column regression). These exercise the real browser engine over fixture sources, not a live backend.
- The new Rust regression failed against the previous implementation before the fix.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
