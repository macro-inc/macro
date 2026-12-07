---
pr: 10767
title: "fix(databases): open a database on the table or view a link names"
date: 2026-11-14
area: "databases"
crates:
  - "sdk"
  - "sdk-mcp"
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/split-router/app-middleware.ts"
  - "apps/web/src/components/app/split-layout/split-router/legacy-route.test.ts"
  - "apps/web/src/features/block-database/component/Block.tsx"
  - "apps/web/src/features/block-database/database-route.ts"
  - "apps/web/src/features/block-database/primitives/view-selection.test.ts"
  - "apps/web/src/features/block-database/primitives/view-selection.ts"
  - "apps/web/src/routes/routes.ts"
  - "docs/agent-guide/databases.md"
  - "docs/agent-guide/navigation.md"
  - "packages/sdk-mcp/src/__snapshots__/tools.entity.json"
  - "packages/sdk-mcp/src/__snapshots__/tools.method.json"
  - "packages/sdk/src/entities/databases/namespace.ts"
  - "packages/sdk/src/entities/databases/table.ts"
  - "packages/sdk/src/entities/databases/view.ts"
  - "packages/sdk/tests/databases.test.ts"
severity: user-facing
source: enriched
---

# fix(databases): open a database on the table or view a link names

[#10767](https://github.com/macro-inc/macro/pull/10767), merged 2026-11-14.

## Symptom

A link to a database opened its default or remembered tab even when the intended destination was a particular table or view.

## Root cause

SDK table and view URLs lacked location parameters, and web selection did not prioritize them.

## Fix

Add table and view IDs to SDK `webUrl()` output. In the web database view, use `followLinkedLocation` to prefer a linked table and view over remembered state.

## How it was found

_not recorded_

## Prevention

Cover URLs, route migration, and view selection in `packages/sdk/tests/databases.test.ts`, `legacy-route.test.ts`, and `view-selection.test.ts`.

## Prior art

None found.
