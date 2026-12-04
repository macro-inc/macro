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
source: backfilled
---

# fix(soup): make GraphQL Done and Undo immediate

[#7391](https://github.com/macro-inc/macro/pull/7391), merged 2026-10-07.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Make GraphQL Soup Done and Undo update the display immediately. Undo is available while the initial write is pending; its server reversal waits for write receipts and uses the original exact notification IDs.
- Keep GraphQL optimistic handling independent of REST row caches. Preserve REST's success-only Undo registration and the non-undoable email-follow-up reminder rule.
- Retain accepted/queued work when sibling writes fail. Undo/Redo retries only failed slices, without borrowing notification IDs from another entity or restoring disposed history entries.

## How it was found

_not recorded_

## Prevention

- **1,320 frontend tests pass** with `TZ=UTC`, including real flat/grouped GraphQL display projections held against stale readers beyond the old retention interval, no-op and partial receipts, typed-identity collisions, Undo/Redo, and follow-up reminders.
- TypeScript and `just check` pass (existing warnings only).
- Browser verification used the patched local frontend against the dev backend and an isolated fixture with the production GraphQL operation, overlay, and projection. An intercepted empty mutation reply restored the row without clicking Undo, left zero pending hides, and preserved the unchanged raw notification state. The test mutation was not sent to the server.
- Additional browser fixtures verified late Redo success/failure preserving the newer Undo target, and the production action displaying “Marked 1 of 2 items as done” with Undo retained for an intercepted mixed receipt.
- Earlier browser checks covered pending Undo, mixed accepted/rejected writes, and Redo with no REST row-data requests or unrelated remounts. Hosted writes were intercepted.

## Prior art

_not recorded_
