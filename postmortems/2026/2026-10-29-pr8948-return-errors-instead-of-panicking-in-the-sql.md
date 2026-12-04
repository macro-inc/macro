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
source: backfilled
---

# fix(databases): return errors instead of panicking in the SQL engine and tools

[#8948](https://github.com/macro-inc/macro/pull/8948), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

A panic inside a database SQL tool call ended the agent turn with no
message to the user. The engine, its writes, view compilation and the
database tools reached `expect`, `unwrap`, `unreachable!` and unchecked
indexing on states that are "impossible" until a mismatched catalog,
host page or tool input makes them real.

The ORDER BY alias/position panic that first surfaced this was fixed at
resolve time in #8940, and the scoped table-name tie in #7615; this PR
does not repeat either.

## Fix

- **CS-57** (`.agents/rules/rust/libraries.md`): no panics on any path a
  request, tool call or message reaches; return a typed error, and never
  recover with `catch_unwind` or a `JoinError`.
- `database_sql`: `RunError` gains `TableNotInCatalog`,
  `ColumnNotInTable`, `UnboundColumn`, `MismatchedValue` and `Internal`.
  The engine, write, view, resolve and fold paths return them instead of
  panicking. The outstanding request now carries the ops it waits on, so
  `feed_ops` needs no `expect`. The row sort drops its `unreachable!` and
  sorts an item key by the column that item selects.
- The wasm boundary falls back to a plain `Error` if an error fails to
  serialize; generated TS types pick up the new variants.
- `databases_sql` reports these to the model as SQL errors;
  `save_database_query` returns a tool error when its block cannot be
  written. `databases` drops its `unreachable!`/`expect` sites by
  construction.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
