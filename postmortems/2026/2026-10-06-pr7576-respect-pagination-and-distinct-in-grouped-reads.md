---
pr: 7576
title: "fix(database-sql): respect pagination and DISTINCT in grouped reads"
date: 2026-10-06
area: "database-sql"
crates:
  - "database_sql"
paths:
  - "crates/database_sql/src/fold.rs"
  - "crates/database_sql/src/fold/test.rs"
severity: user-facing
source: backfilled
---

# fix(database-sql): respect pagination and DISTINCT in grouped reads

[#7576](https://github.com/macro-inc/macro/pull/7576), merged 2026-10-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Grouped SQL reads can return too many or duplicate results. Apply the shared pagination rule to server-grouped bins, and deduplicate aggregate result rows before applying `LIMIT`/`OFFSET`.

- `SELECT stage, COUNT(*) FROM deals GROUP BY stage ORDER BY 2 DESC LIMIT 1` previously returned every group. It now returns only the largest group, and handles zero limits and offsets past the end.
- `SELECT DISTINCT COUNT(*) FROM deals GROUP BY stage ORDER BY 1` previously returned `[1, 1, 2]` for three groups with those counts. It now returns `[1, 2]`; `LIMIT 1 OFFSET 1` returns `[2]`.

Validation on this PR branch:

- `nix develop --command env -u SQLX_OFFLINE cargo test -p database_sql`: 138 passed.
- `nix develop --command just check`: passed.
- Built release WebAssembly and ran it in Chromium: 13 fixture-based browser cases passed (six existing read transcripts and seven grouping/pagination regression cases). These exercise the real browser engine over fixture sources, not a live backend.
- Both new Rust regressions failed against the previous implementation before their fixes.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
