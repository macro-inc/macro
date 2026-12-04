---
pr: 9001
title: "fix(databases): keep column names stable while saving"
date: 2026-10-28
area: "databases"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-database/browser-test/rename-data.ts"
  - "apps/web/src/features/block-database/browser-test/rename.browser.e2e.ts"
  - "apps/web/src/features/block-database/browser-test/rename.html"
  - "apps/web/src/features/block-database/browser-test/rename.tsx"
  - "apps/web/src/features/block-database/queries/detail-cache.ts"
  - "apps/web/src/features/block-database/queries/editor-api.test.ts"
  - "apps/web/src/features/block-database/queries/editor-api.ts"
  - "docs/agent-guide/databases.md"
severity: user-facing
source: backfilled
---

# fix(databases): keep column names stable while saving

[#9001](https://github.com/macro-inc/macro/pull/9001), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

Saving a column rename could briefly restore the old header label before
its schema refetch finished.

MACRO-01a1792e-6c8c-7b39-8bf3-6d47c567ea8e

## Fix

- Patch column placement labels in the cached database schema before sending
  rename operations. Cancel older reads first and restore only refused column
  labels on failure, preserving unrelated edits and newer renames.
- Keep the existing header keys by column ID. They already preserve header
  identity, so no header rendering change is needed.
- Update only the display label optimistically; keep the SQL identifier until
  the service confirms the schema, so pending reads use the stored name.
- Add adapter regressions and a desktop/phone browser regression covering
  delayed writes, delayed schema refreshes, header identity, and reload.
  Browser proof uses the real schema query, mutation adapter, controller,
  and grid with an intercepted synthetic service; no hosted data is changed.
- Document the rename behavior and browser regression command.

Preview: https://wolf-macro-google:3023/app/ (hosted dev backend; sign in on
this hostname and trust the repository development CA).

Both desktop screenshots show the committed rename while the schema refresh
is held: before it returns to **Name**, after it stays **Task**.

| Before | After |
| --- | --- |
|  |  |

Phone after:

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-database/browser-test/rename-data.ts`
- `apps/web/src/features/block-database/browser-test/rename.browser.e2e.ts`
- `apps/web/src/features/block-database/browser-test/rename.html`
- `apps/web/src/features/block-database/browser-test/rename.tsx`
- `apps/web/src/features/block-database/queries/editor-api.test.ts`

## Prior art

_not recorded_
