---
pr: 8948
title: "fix(databases): return errors instead of panicking in the SQL engine and tools"
date: 2026-10-29
area: "databases"
crates:
  - "database_sql"
  - "databases"
  - "databases_sql"
  - "web"
paths:
  - ".agents/rules/rust/libraries.md"
  - "apps/web/src/lib/core/database-sql/generated/types.ts"
  - "crates/database_sql/src/engine.rs"
  - "crates/database_sql/src/engine/test.rs"
  - "crates/database_sql/src/fold.rs"
  - "crates/database_sql/src/fold/sort.rs"
  - "crates/database_sql/src/resolve/filter.rs"
  - "crates/database_sql/src/run.rs"
  - "crates/database_sql/src/split.rs"
  - "crates/database_sql/src/split/pushdown.rs"
  - "crates/database_sql/src/view.rs"
  - "crates/database_sql/src/view/board.rs"
  - "crates/database_sql/src/view/compile.rs"
  - "crates/database_sql/src/wasm.rs"
  - "crates/database_sql/src/write.rs"
  - "crates/databases/src/domain/service/column_types.rs"
  - "crates/databases/src/domain/service/storage.rs"
  - "crates/databases/src/domain/starter.rs"
  - "crates/databases_sql/src/service.rs"
  - "crates/databases_sql/src/service/schema.rs"
  - "crates/databases_sql/src/toolset.rs"
  - "crates/databases_sql/src/toolset/save_database_query.rs"
severity: user-facing
source: enriched
---

# fix(databases): return errors instead of panicking in the SQL engine and tools

[#8948](https://github.com/macro-inc/macro/pull/8948), merged 2026-10-29.

## Symptom

A database SQL tool panic could end the agent's turn without a reply.

## Root cause

The SQL engine and tool paths used assertions and unchecked indexing for catalog, host-result, and input invariants that could fail at runtime.

## Fix

`crates/database_sql/src/engine.rs` and the SQL fold and resolve code return typed errors for inconsistent state. The library rule documents the same requirement for request, tool, and message paths.

## How it was found

An earlier ORDER BY resolver panic surfaced the failure mode.

## Prevention

`crates/database_sql/src/engine/test.rs` checks that a select resolved against a different catalog returns an error.

## Prior art

- [#8940](https://github.com/macro-inc/macro/pull/8940): Fixed the row sort-key panic that exposed the tool failure mode.
