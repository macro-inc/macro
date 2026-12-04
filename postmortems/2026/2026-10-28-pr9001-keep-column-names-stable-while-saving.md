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
source: enriched
---

# fix(databases): keep column names stable while saving

[#9001](https://github.com/macro-inc/macro/pull/9001), merged 2026-10-28.

## Symptom

A renamed database column could briefly show its old label while the schema refreshed.

## Root cause

The cached schema's display label was not patched before the rename request.

## Fix

The database editor patches column labels optimistically and cancels older detail reads. `detail-cache.ts` rolls back only refused changes, and the SQL identifier stays unchanged until confirmation.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/block-database/queries/editor-api.test.ts` checks optimistic cache behavior. `apps/web/src/features/block-database/browser-test/rename.browser.e2e.ts` tests delayed responses, header identity, and reload.

## Prior art

None found.
