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
source: backfilled
---

# fix(database): open drafts immediately and avoid refresh races

[#7994](https://github.com/macro-inc/macro/pull/7994), merged 2026-10-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Creating a database could wait on a slow discovery refresh before returning its already-committed ID. The slash action also downloaded its creation module before showing or anchoring a placeholder, allowing a moved caret to change the insertion point.

Show and anchor “Creating database…” before loading the creation module. Cancel if the user removes that placeholder during loading; preserve the insertion point if they move the caret. Return the committed database ID immediately and refresh discovery in the background. New question drafts also bypass the saved-answer viewport gate.

Fix the frequent “The latest data could not be refreshed” error: cache-only and cache-first probes previously shared an urql operation key with network refreshes. A refresh could join a probe and never fetch. Read those probes directly from the normalized cache host, preserving independent network operations. Clear old warnings after successful background reads, protect newer successes from older failures, and include retained-row loading/errors in the read state.

Validation:
- Focused frontend suites and TypeScript checking passed; `just check` passed.
- Three real cache-exchange concurrency regressions fail against the original implementation and pass with the fix; an after-write refresh also lands while the initial cache probe is pending.
- A real browser on an isolated local stack loaded 12 database rows and created a column without a refresh warning.
- A real browser held the slash action’s module download, verified the placeholder appeared before any create request, moved the caret, and confirmed creation stayed at the original insertion point.

No database writes are automatically retried.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-database/queries/table-rows.test.tsx`
- `apps/web/src/features/database/primitives/table-controller.test.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/DatabaseQuery.test.tsx`
- `apps/web/src/lib/core/component/LexicalMarkdown/plugins/actions/insert-database.test.ts`
- `apps/web/src/lib/queries/database-sql/create-database-sql-query.test.ts`
- `apps/web/src/lib/queries/database-sql/graphql-source.test.ts`
- `apps/web/src/lib/queries/storage/databases.test.ts`

## Prior art

_not recorded_
