---
pr: 7616
title: "fix(databases): preserve selected source in question previews"
date: 2026-10-29
area: "databases"
crates:
  - "web"
paths:
  - "apps/web/src/features/database-query/queries/app-query-source.test.ts"
  - "apps/web/src/features/database-query/queries/app-query-source.ts"
  - "apps/web/src/features/database-query/queries/question-capabilities.test.ts"
  - "apps/web/src/features/database-query/queries/question-capabilities.ts"
  - "docs/agent-guide/databases.md"
severity: user-facing
source: enriched
---

# fix(databases): preserve selected source in question previews

[#7616](https://github.com/macro-inc/macro/pull/7616), merged 2026-10-29.

## Symptom

A draft question preview could fail with an ambiguous table even after the user selected a database.

## Root cause

The question capabilities did not forward the read context, so the browser SQL adapter lost the explicit database ID before lookup.

## Fix

`question-capabilities.ts` forwards the read context and `app-query-source.ts` passes the selected ID to the SQL engine. Automatic questions retain unscoped lookup.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/database-query/queries/app-query-source.test.ts` and `question-capabilities.test.ts` cover source selection and forwarding.

## Prior art

- [#7615](https://github.com/macro-inc/macro/pull/7615): made the SQL engine prefer the selected database during table resolution.
