---
pr: 2327
title: "fix(email): remove draft saving spinner from compose"
date: 2026-04-01
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/block-email/component/compose/Compose.tsx"
  - "js/app/packages/block-email/component/compose/ComposeContext.ts"
  - "js/app/packages/block-email/component/compose/ComposeToolbar.tsx"
severity: user-facing
source: enriched
---

# fix(email): remove draft saving spinner from compose

[#2327](https://github.com/macro-inc/macro/pull/2327), merged 2026-04-01.

## Symptom

The delete-draft button in new messages and thread replies disappeared while autosave ran.

## Root cause

The reply and compose toolbars used lagged mutation state to swap the trash button for a spinner.

## Fix

Show the delete action whenever a saved draft exists in `BaseInput.tsx` and `compose/ComposeToolbar.tsx`. Remove the draft-saving UI state and shorten both autosave debounces to 500 ms.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
