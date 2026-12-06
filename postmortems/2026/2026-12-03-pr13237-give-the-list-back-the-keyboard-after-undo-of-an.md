---
pr: 13237
title: "fix(email): give the list back the keyboard after Undo of an open email's Trash"
date: 2026-12-03
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-email/component/useEmailThreadTools.tsx"
  - "apps/web/src/features/email-view/components/EmailDetailView.tsx"
  - "apps/web/src/features/email-view/components/EmailList.tsx"
  - "apps/web/src/features/email-view/email-view-context.tsx"
  - "apps/web/src/features/email-view/use-email-detail-list-navigation.test.ts"
  - "apps/web/src/features/email-view/use-email-detail-list-navigation.ts"
  - "apps/web/src/features/email-view/views/email-detail.tsx"
  - "apps/web/src/features/next-soup/actions/make-delete-action.test.ts"
  - "apps/web/src/features/next-soup/actions/make-delete-action.ts"
  - "apps/web/src/features/next-soup/actions/use-block-entity-commands.ts"
  - "apps/web/tests/email-e2e/organise-state.spec.ts"
severity: user-facing
source: enriched
---

# fix(email): give the list back the keyboard after Undo of an open email's Trash

[#13237](https://github.com/macro-inc/macro/pull/13237), merged 2026-12-03.

## Symptom

Trashing an open email could drop keyboard focus, and Undo could leave Mail shortcuts inactive until the user clicked the list.

## Root cause

The thread closed without restoring list focus, and the Undo notice had no callback to position the keyboard on the restored list row.

## Fix

`EmailDetailView.tsx` returns focus to the mounted list after Trash. `useEmailThreadTools.tsx` forwards the Undo outcome, and the list navigation code focuses the restored row when it appears if the user has not moved elsewhere.

## How it was found

_not recorded_

## Prevention

`use-email-detail-list-navigation.test.ts`, `make-delete-action.test.ts`, and `apps/web/tests/email-e2e/organise-state.spec.ts` cover focus after Trash and Undo.

## Prior art

None found.
