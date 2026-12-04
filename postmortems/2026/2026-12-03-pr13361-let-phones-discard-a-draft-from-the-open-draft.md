---
pr: 13361
title: "fix(email): let phones discard a draft from the open draft and its row"
date: 2026-12-03
area: "email"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/email.mdx"
  - "apps/web/src/components/icon/system/README.md"
  - "apps/web/src/features/email-compose/components/mobile-compose-actions.tsx"
  - "apps/web/src/features/email-compose/components/mobile-reply-toolbar.tsx"
  - "apps/web/src/features/email-compose/views/compose-toolbar.tsx"
  - "apps/web/src/features/email-compose/views/reply-input.tsx"
  - "apps/web/src/features/next-soup/actions/make-discard-draft-action.test.ts"
  - "apps/web/src/features/next-soup/actions/make-discard-draft-action.ts"
  - "apps/web/src/features/soup/createSoupEntityActions.test.ts"
  - "apps/web/src/features/soup/createSoupEntityActions.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email): let phones discard a draft from the open draft and its row

[#13361](https://github.com/macro-inc/macro/pull/13361), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

On a phone, a draft opened from Mail's Drafts had no way to be discarded. The composer's header held only Attach, the send time and Send. Its Back sheet offers Delete Draft only after an edit made in this session, so an untouched draft could only be left as it was. The row's long-press sheet had Delete, which moves the thread to Trash, but not Discard draft, which desktop's row menu offers.

## Fix

Desktop is the precedent: the composers' trash button, and Discard draft in the row's menu.

- `email-compose/components/mobile-compose-actions.tsx`: the phone composer header takes an optional discard control, a trash button placed first, as in desktop's toolbar.
- `email-compose/views/compose-toolbar.tsx`: the phone standalone composer shows it when the composer has a draft. It is labelled Delete draft and runs the same `onDelete` with the same disabled state as desktop.
- `email-compose/views/reply-input.tsx`, `components/mobile-reply-toolbar.tsx`: the phone reply shows it as desktop's reply does: Delete draft once saved, Discard before that, running `deleteDraftAndReset`.
- `soup/createSoupEntityActions.ts`: a draft row's actions list Discard draft just above Delete. This is the phone long-press sheet and also desktop's right-click menu, matching the row command menu, which already had it. The icon is `x-circle`, so it doesn't look like Delete's trash beside it. The icon README records the choice.
- `next-soup/actions/make-discard-draft-action.ts`: a row in the Scheduled tab is a draft with a schedule. It has to be unscheduled before it can be discarded, and reading the thread's drafts leaves it out. So the action now leaves scheduled rows out, instead of showing Discard draft there and doing nothing, which the shortcut already did.
- Tests: Discard draft is in a draft row's actions and acts on that row, and the action leaves out a scheduled draft. Both fail without the change.
- Docs: a Drafts section on the email help page, and the phone controls in the agent guide.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/actions/make-discard-draft-action.test.ts`
- `apps/web/src/features/soup/createSoupEntityActions.test.ts`

## Prior art

_not recorded_
