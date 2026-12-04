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
source: enriched
---

# fix(databases): reject unavailable SQL database scopes

[#7611](https://github.com/macro-inc/macro/pull/7611), merged 2026-10-07.

## Symptom

A query specifying an unavailable database could read or modify a different accessible database.

## Root cause

The database scope check ran on the saved-query path only. Shared `ViewerCatalog` construction could proceed without the requested explicit database.

## Fix

Validate an explicit scope in the shared catalog builder in `crates/databases_sql/src/service.rs`. Return `SqlError::NotFound` before name resolution when the database is unavailable.

## How it was found

The PR body records reproducing a read against an accessible fixture despite requesting an unavailable database.

## Prevention

`crates/databases_sql/src/service/test.rs` adds missing-scope read, update, and rename cases, plus a valid-scope join case.

## Prior art

None found.
