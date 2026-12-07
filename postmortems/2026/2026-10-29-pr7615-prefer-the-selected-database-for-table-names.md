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
source: enriched
---

# fix(database-sql): prefer the selected database for table names

[#7615](https://github.com/macro-inc/macro/pull/7615), merged 2026-10-29.

## Symptom

An unqualified table name shared across databases could remain ambiguous or resolve to a different database after one was selected.

## Root cause

The SQL catalog did not carry the selected database ID into name resolution.

## Fix

Carry the selected scope through the catalog, wire schema, and browser client. In `database_sql/src/resolve/names.rs`, prefer the selected database for unqualified names while preserving explicit qualifiers.

## How it was found

_not recorded_

## Prevention

Add resolution and scoped catalog coverage in `crates/database_sql/src/resolve/test.rs`, `catalog/schema/test/scopes.rs`, and `engine/test/transcripts.rs`.

## Prior art

None found.
