---
pr: 10768
title: "fix(database-sql): name the select item a query cannot use"
date: 2026-11-13
area: "database-sql"
crates:
  - "database_sql"
paths:
  - "crates/database_sql/src/parse/parser/select.rs"
  - "crates/database_sql/src/parse/test.rs"
severity: user-facing
source: enriched
---

# fix(database-sql): name the select item a query cannot use

[#10768](https://github.com/macro-inc/macro/pull/10768), merged 2026-11-13.

## Symptom

A rejected second or later select item yielded an error pointing at the preceding comma.

## Root cause

`separated_list1` could backtrack when its next `aliased_item` failed.

## Fix

Use `cut(aliased_item)` in `database_sql/src/parse/parser/select.rs`. The error now points to the required item after the comma.

## How it was found

_not recorded_

## Prevention

Added rejected-literal and trailing-comma cases in `database_sql/src/parse/test.rs`.

## Prior art

None found.
