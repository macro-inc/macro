---
pr: 7611
title: "fix(databases): reject unavailable SQL database scopes"
date: 2026-10-07
area: "databases"
crates:
  - "databases_sql"
paths:
  - "crates/databases_sql/src/service.rs"
  - "crates/databases_sql/src/service/test.rs"
  - "crates/databases_sql/src/service/test/scopes.rs"
  - "docs/AGENT_GUIDE/databases.md"
severity: user-facing
source: backfilled
---

# fix(databases): reject unavailable SQL database scopes

[#7611](https://github.com/macro-inc/macro/pull/7611), merged 2026-10-07.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

An explicit `QueryDatabase.databaseId` could be missing or inaccessible while SQL still resolved against another accessible database. In a live local Claude session, `SELECT "Name", "Amount" FROM "AI Torture"` with database ID `00000000-0000-0000-0000-000000000042` returned three rows from the real accessible fixture. The same fallback also allowed updates and schema renames against an unintended accessible database.

Move the existing saved-query scope check into the shared SQL catalog path. Reads, row writes, and schema commands now reject unavailable scopes before resolving names or reading rows. Valid selections continue to allow qualified joins across accessible databases. Authorization stays in the SQL/Databases domain services, and writes still require an edit receipt; no persistence queries or schema changed. Update the app agent guide with the scope requirement.

Validation:
- Before the fix, three new adapter regressions failed: SELECT read the fallback database, UPDATE applied one change, and ALTER DATABASE renamed it. The valid-scope cross-database join control passed.
- After the fix, all 55 tests passed with `cargo test -p databases_sql --features ai_tools -- --test-threads=4`, including nonexistent and inaccessible scope cases. Run from the repository root inside Nix with `SQLX_OFFLINE` unset and isolated local Postgres.
- `just check` and `git diff --check` passed.
- Live browser/Claude reproduction confirmed the original invalid-ID fallback; the fix was verified through the affected SQL service test suite.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
