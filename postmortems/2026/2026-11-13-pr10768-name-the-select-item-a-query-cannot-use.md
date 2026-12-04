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
source: backfilled
---

# fix(database-sql): name the select item a query cannot use

[#10768](https://github.com/macro-inc/macro/pull/10768), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

When the second or a later item of a select list was refused, the parser backed out of the list and reported "expected FROM, found ," at the comma. Agents then looked for a stray comma instead of the item the engine cannot run.

## Fix

After a comma the next select item is required (`cut`), so the error names that item where it stands. Parser rejection tests cover a refused literal and a trailing comma.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
