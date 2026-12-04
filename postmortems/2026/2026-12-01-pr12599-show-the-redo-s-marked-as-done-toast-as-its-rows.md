---
pr: 12599
title: "fix(notifications): show the redo's marked-as-done toast as its rows leave"
date: 2026-12-01
area: "notifications"
crates:
  - "web"
paths:
  - "apps/web/src/features/entity/extractors-notification/notification-actions.test.tsx"
  - "apps/web/src/features/entity/extractors-notification/notification-actions.tsx"
  - "apps/web/src/features/next-soup/actions/graphql-done-operation.ts"
  - "apps/web/src/features/next-soup/actions/make-mark-done-action.pending.test.tsx"
  - "apps/web/src/features/next-soup/actions/make-mark-done-action.ts"
  - "apps/web/src/lib/queries/undo.test.ts"
  - "apps/web/src/lib/queries/undo.ts"
severity: user-facing
source: enriched
---

# fix(notifications): show the redo's marked-as-done toast as its rows leave

[#12599](https://github.com/macro-inc/macro/pull/12599), merged 2026-12-01.

## Symptom

Redo hid rows immediately but delayed the Marked as Done toast and could leave the redone action unavailable to the Undo shortcut.

## Root cause

The undo stack waited for the redo write to finish before restoring its entry and showing the toast, even though row removal was optimistic.

## Fix

`queries/undo.ts` restores the entry and lets opted-in actions show the toast at the optimistic transition. Done and notification actions order a subsequent Undo behind the redo write and restore the previous display if redo fails.

## How it was found

Pausing the dev cache delayed the toast by over ten seconds after rows disappeared.

## Prevention

`apps/web/src/lib/queries/undo.test.ts`, `apps/web/src/features/next-soup/actions/make-mark-done-action.pending.test.tsx`, and `apps/web/src/features/entity/extractors-notification/notification-actions.test.tsx` cover pending redo and Undo.

## Prior art

- [#12492](https://github.com/macro-inc/macro/pull/12492): Made the initial Mark Done toast immediate.
