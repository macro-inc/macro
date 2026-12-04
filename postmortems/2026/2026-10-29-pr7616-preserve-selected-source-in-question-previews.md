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
source: backfilled
---

# fix(databases): preserve selected source in question previews

[#7616](https://github.com/macro-inc/macro/pull/7616), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

Draft database questions discarded the selected database ID before executing SQL. Previewing a question could fail as ambiguous when accessible databases shared the same database and table names, even though saved questions already retained their source.

## Fix

- Forward the read context through question capabilities and pass the explicit database ID to the browser SQL engine.
- Keep the full authorized viewer catalog, existing result-source validation, and unscoped Automatic questions.
- Add adapter regression coverage and document source selection in question previews.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/database-query/queries/app-query-source.test.ts`
- `apps/web/src/features/database-query/queries/question-capabilities.test.ts`

## Prior art

_not recorded_
