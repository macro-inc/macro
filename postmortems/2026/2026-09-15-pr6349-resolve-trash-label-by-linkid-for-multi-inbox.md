---
pr: 6349
title: "fix(email): resolve TRASH label by linkId for multi-inbox"
date: 2026-09-15
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-email/component/TopBar.tsx"
  - "apps/web/src/features/next-soup/actions/make-delete-action.ts"
  - "apps/web/src/features/next-soup/trash-emails.test.ts"
  - "apps/web/src/features/next-soup/utils.ts"
severity: user-facing
source: backfilled
---

# fix(email): resolve TRASH label by linkId for multi-inbox

[#6349](https://github.com/macro-inc/macro/pull/6349), merged 2026-09-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

When an account has multiple inboxes linked, `getUserLabels()` returns labels across all inboxes. Previously `trashEmails` used `labels.find(l => l.providerLabelId === 'TRASH')`, which always picked the first TRASH label regardless of which inbox the thread belongs to.

When deleting threads belonging to subsequent inboxes, this resulted in a `404 Not Found (Label not found)` error from the backend because `email_labels.id` did not match the thread's `link_id`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/trash-emails.test.ts`

## Prior art

_not recorded_
