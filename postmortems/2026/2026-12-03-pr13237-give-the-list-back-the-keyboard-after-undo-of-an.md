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
source: backfilled
---

# fix(email): give the list back the keyboard after Undo of an open email's Trash

[#13237](https://github.com/macro-inc/macro/pull/13237), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Trashing the open email in Mail (`#`, or Delete in the menu after its subject) closes its view, and Undo in the notice then left the keyboard on the page, so Mail's shortcuts did nothing until a click; with the reading pane on, the Trash itself dropped the keyboard there too. Now the list takes the keyboard when the view closes with the Trash, and Undo gives it back to the list and puts the list's cursor on the restored email once it is listed, as Undo of a done does, except when another split has the keyboard, another email was opened since, or on a touch screen. The new unit tests and three email e2e tests (open email, reading pane, the subject's menu) fail without the change.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-view/use-email-detail-list-navigation.test.ts`
- `apps/web/src/features/next-soup/actions/make-delete-action.test.ts`
- `apps/web/tests/email-e2e/organise-state.spec.ts`

## Prior art

_not recorded_
