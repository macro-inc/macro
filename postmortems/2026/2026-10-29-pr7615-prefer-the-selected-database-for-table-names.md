---
pr: 7615
title: "fix(database-sql): prefer the selected database for table names"
date: 2026-10-29
area: "database-sql"
crates:
  - "database_sql"
  - "databases"
  - "web"
paths:
  - "apps/web/src/lib/core/database-sql/generated/types.ts"
  - "crates/database_sql/AGENTS.md"
  - "crates/database_sql/examples/repl.rs"
  - "crates/database_sql/fixtures/catalogs/scoped.json"
  - "crates/database_sql/src/catalog.rs"
  - "crates/database_sql/src/catalog/schema.rs"
  - "crates/database_sql/src/catalog/schema/test.rs"
  - "crates/database_sql/src/catalog/schema/test/scopes.rs"
  - "crates/database_sql/src/engine/test/transcripts.rs"
  - "crates/database_sql/src/resolve/names.rs"
  - "crates/database_sql/src/resolve/test.rs"
  - "crates/database_sql/src/test_support.rs"
  - "crates/databases/src/domain/service/storage/query.rs"
  - "docs/agent-guide/databases.md"
severity: user-facing
source: backfilled
---

# fix(database-sql): prefer the selected database for table names

[#7615](https://github.com/macro-inc/macro/pull/7615), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

Selecting a database did not disambiguate an unqualified table name shared by differently named databases. Queries could fail as ambiguous or choose another database's table based on capitalization.

## Fix

- Retain the selected database ID in the SQL catalog and prefer its tables when resolving unqualified names in native and browser execution.
- Preserve explicit database-qualified joins, unscoped ambiguity, and unique names outside the selected database.
- Regenerate the optional TypeScript catalog scope field and update the host-owned storage catalog constructor.
- Add scope-resolution regressions and document database selection semantics.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/database_sql/src/test_support.rs`

## Prior art

_not recorded_
