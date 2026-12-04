---
pr: 10291
title: "fix(command): make Enter act on the list for the text on screen"
date: 2026-11-11
area: "command"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/CommandMenu.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.tsx"
  - "apps/web/src/lib/core/util/run-when-current.test.ts"
  - "apps/web/src/lib/core/util/run-when-current.ts"
severity: user-facing
source: backfilled
---

# fix(command): make Enter act on the list for the text on screen

[#10291](https://github.com/macro-inc/macro/pull/10291), merged 2026-11-11.

## Symptom

_not recorded_

## Root cause

The command and mentions menus debounce their query by 60 ms. Enter pressed within that delay acted on the previous query's list: it opened or inserted an item for text the person had already typed past.

## Fix

- Add `createRunWhenCurrent`: an action runs at once when the list matches the typed text, otherwise it waits for the list to catch up, and is dropped if the menu closes first.
- Enter and Shift+Enter in the command menu, and Enter in the mentions menu, act on the highlighted row through it.
- Unit tests cover the immediate, waiting, and dropped cases.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/util/run-when-current.test.ts`

## Prior art

_not recorded_
