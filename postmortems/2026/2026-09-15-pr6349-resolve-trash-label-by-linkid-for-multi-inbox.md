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
source: enriched
---

# fix(email): resolve TRASH label by linkId for multi-inbox

[#6349](https://github.com/macro-inc/macro/pull/6349), merged 2026-09-15.

## Symptom

Deleting a thread from another linked inbox could return HTTP 404 with “Label not found.”

## Root cause

`trashEmails` selected the first TRASH label from a multi-inbox label response without matching the thread's `linkId`.

## Fix

Pass link IDs from call sites and resolve missing ones through the thread or list cache and query fallback. Select and store each thread's inbox-specific TRASH label for deletion and undo.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/next-soup/trash-emails.test.ts` covers multi-inbox trash and undo and resolving a missing link ID.

## Prior art

None found.
