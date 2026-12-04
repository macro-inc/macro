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
source: backfilled
---

# fix(databases): bound SQL expression stack depth

[#7617](https://github.com/macro-inc/macro/pull/7617), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

SQL within the 256 KiB request limit could overflow the process stack: deeply nested conditions recurse through the parser, and long flat filters build deeply nested binary expressions.

## Fix

- Reject more than 64 structural parenthesis levels before parsing, returning a parse error at the first excessive opening parenthesis.
- Build balanced AND, OR, and IN pushdown expressions so long valid filters serialize, clone, and drop safely.
- Cover nesting boundaries, quoted parentheses, malformed input, and 10,000-term filters with regression tests.
- Document the limit and the shared engine's stack-safety constraints.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
