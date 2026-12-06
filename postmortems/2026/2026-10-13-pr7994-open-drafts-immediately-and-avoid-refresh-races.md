---
pr: 7994
title: "fix(database): open drafts immediately and avoid refresh races"
date: 2026-10-13
area: "database"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-database/queries/table-rows.test.tsx"
  - "apps/web/src/features/block-database/queries/table-rows.ts"
  - "apps/web/src/features/database/primitives/table-controller.test.ts"
  - "apps/web/src/features/database/primitives/table-controller.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DatabaseQuery.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DatabaseQuery.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/actions/actions.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/actions/insert-database.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/actions/insert-database.ts"
  - "apps/web/src/lib/queries/database-sql/create-database-sql-query.test.ts"
  - "apps/web/src/lib/queries/database-sql/create-database-sql-query.ts"
  - "apps/web/src/lib/queries/database-sql/graphql-source.test.ts"
  - "apps/web/src/lib/queries/database-sql/graphql-source.ts"
  - "apps/web/src/lib/queries/storage/databases.test.ts"
  - "apps/web/src/lib/queries/storage/databases.ts"
  - "docs/AGENT_GUIDE/databases.md"
severity: user-facing
source: enriched
---

# fix(database): open drafts immediately and avoid refresh races

[#7994](https://github.com/macro-inc/macro/pull/7994), merged 2026-10-13.

## Symptom

Database creation could wait on a refresh and a slash action could insert at a moved caret. Database reads could also show a refresh warning.

## Root cause

Create awaited discovery after committing, and the slash action loaded its module before anchoring. Cache probes shared an urql operation key with network refreshes.

## Fix

Anchor a placeholder before loading and return the database ID before discovery refresh. Read cache probes directly from the normalized cache host and protect newer successes from older failures.

## How it was found

A browser reproduction held the creation module load, and concurrency regressions reproduced the joined refresh.

## Prevention

Cover insertion in `insert-database.test.ts` and read races in `apps/web/src/lib/queries/database-sql/` tests and `table-rows.test.tsx`.

## Prior art

None found.
