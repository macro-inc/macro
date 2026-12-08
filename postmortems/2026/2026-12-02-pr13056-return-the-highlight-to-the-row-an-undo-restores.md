---
pr: 13056
title: "fix(mark-done): return the highlight to the row an Undo restores"
date: 2026-12-02
area: "mark-done"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/email-view-context.test.tsx"
  - "apps/web/src/features/email-view/email-view-context.tsx"
  - "apps/web/src/features/email-view/use-email-detail-list-navigation.test.ts"
  - "apps/web/src/features/email-view/use-email-detail-list-navigation.ts"
  - "apps/web/src/features/home/components/HomeList.tsx"
  - "apps/web/src/features/home/home-open-row.test.ts"
  - "apps/web/src/features/home/home-open-row.ts"
  - "apps/web/src/features/next-soup/actions/make-mark-done-action.pending.test.tsx"
  - "apps/web/src/features/next-soup/actions/make-mark-done-action.test.ts"
  - "apps/web/src/features/next-soup/actions/make-mark-done-action.ts"
  - "apps/web/src/features/next-soup/actions/open-entity.ts"
  - "apps/web/src/features/next-soup/actions/restore-row-focus.test.ts"
  - "apps/web/src/features/next-soup/actions/restore-row-focus.ts"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(mark-done): return the highlight to the row an Undo restores

[#13056](https://github.com/macro-inc/macro/pull/13056), merged 2026-12-02.

## Symptom

Undoing Mark done could restore a row without restoring its highlight. In Mail, the reading pane could stay on the next thread too.

## Root cause

Focus was requested before the list observed the restored row, and a replaced thread view could retain the old Undo navigation callback.

## Fix

`restore-row-focus` waits until the row exists before focusing it. Home and Mail use the helper, and Mail avoids navigation from a detail view that has left its split.

## How it was found

_not recorded_

## Prevention

`restore-row-focus.test.ts`, `make-mark-done-action.test.ts`, `home-open-row.test.ts`, and `use-email-detail-list-navigation.test.ts` cover restoration.

## Prior art

None found.
