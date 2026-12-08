---
pr: 404
title: "fix(history): filter deleted items from command and mentions menus"
date: 2025-12-02
area: "history"
crates: []
paths:
  - "js/app/packages/app/component/command/useCommandItems.ts"
  - "js/app/packages/core/component/LexicalMarkdown/component/menu/MentionsMenu.tsx"
severity: user-facing
source: enriched
---

# fix(history): filter deleted items from command and mentions menus

[#404](https://github.com/macro-inc/macro/pull/404), merged 2025-12-02.

## Symptom

Deleted history items appeared in the command menu and the editor mentions menu.

## Root cause

The filters in `useCommandItems.ts` and `MentionsMenu.tsx` did not check the deletion timestamp.

## Fix

Filter out command items with `deletedAt` in `useCommandItems`. In `allItemFilter`, apply the same check to mention candidates whose kind is `item`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
