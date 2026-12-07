---
pr: 7617
title: "fix(databases): bound SQL expression stack depth"
date: 2026-10-29
area: "databases"
crates:
  - "database_sql"
paths:
  - "crates/database_sql/AGENTS.md"
  - "crates/database_sql/src/engine/test.rs"
  - "crates/database_sql/src/engine/test/limits.rs"
  - "crates/database_sql/src/parse/parser.rs"
  - "crates/database_sql/src/parse/test.rs"
  - "crates/database_sql/src/parse/test/nesting.rs"
  - "crates/database_sql/src/split/pushdown.rs"
  - "docs/agent-guide/databases.md"
severity: user-facing
source: enriched
---

# fix(databases): bound SQL expression stack depth

[#7617](https://github.com/macro-inc/macro/pull/7617), merged 2026-10-29.

## Symptom

SQL requests within the request size limit could overflow the stack.

## Root cause

The parser recursed through nested conditions, and flat boolean filters produced deeply nested binary pushdown expressions.

## Fix

The parser checks structural nesting before descent and returns a parse error above 64 levels. `split/pushdown.rs` builds balanced AND, OR, and IN expressions.

## How it was found

_not recorded_

## Prevention

`database_sql/src/parse/test/nesting.rs` and `src/engine/test/limits.rs` cover nesting boundaries, quoted parentheses, and long flat filters.

## Prior art

None found.
