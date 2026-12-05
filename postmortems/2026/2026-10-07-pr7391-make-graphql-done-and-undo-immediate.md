---
pr: 7391
title: "fix(soup): make GraphQL Done and Undo immediate"
date: 2026-10-07
area: "soup"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/actions/graphql-done-operation.test.ts"
  - "apps/web/src/features/next-soup/actions/graphql-done-operation.ts"
  - "apps/web/src/features/next-soup/actions/graphql-done-optimism.ts"
  - "apps/web/src/features/next-soup/actions/make-mark-done-action.pending.test.tsx"
  - "apps/web/src/features/next-soup/actions/make-mark-done-action.test.ts"
  - "apps/web/src/features/next-soup/actions/make-mark-done-action.ts"
  - "apps/web/src/features/next-soup/actions/tests/done-write-fixture.ts"
  - "apps/web/src/features/next-soup/utils.test.ts"
  - "apps/web/src/features/next-soup/utils.ts"
  - "apps/web/src/lib/core/component/Toast/Toast.tsx"
  - "apps/web/src/lib/queries/undo.test.ts"
  - "apps/web/src/lib/queries/undo.ts"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: enriched
---

# fix(soup): make GraphQL Done and Undo immediate

[#7391](https://github.com/macro-inc/macro/pull/7391), merged 2026-10-07.

## Symptom

GraphQL Soup Done and Undo did not update the display immediately while writes were pending.

## Root cause

The mark-done action coupled Undo registration to successful writes and used optimistic handling shared with REST row caches.

## Fix

`make-mark-done-action.ts` registers GraphQL Undo immediately and delegates display intent to `graphql-done-optimism.ts`. `graphql-done-operation.ts` tracks write receipts and reverses the exact accepted notification IDs, retaining accepted siblings when parts fail.

## How it was found

_not recorded_

## Prevention

`graphql-done-operation.test.ts`, `make-mark-done-action.pending.test.tsx`, and `undo.test.ts` cover pending operations, partial receipts, and undo history behavior.

## Prior art

- [#7300](https://github.com/macro-inc/macro/pull/7300): Earlier work on immediate Done and Undo with safe unarchive.
