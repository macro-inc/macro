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
source: enriched
---

# fix(command): make Enter act on the list for the text on screen

[#10291](https://github.com/macro-inc/macro/pull/10291), merged 2026-11-11.

## Symptom

Pressing Enter immediately after typing in the command or mentions menu could act on an older result.

## Root cause

The visible input updated ahead of the menus' debounced query and action handlers used the previous list during that interval.

## Fix

`createRunWhenCurrent` delays actions until the result query matches the input and drops them when the menu closes. The command menu and mentions menu route selection through it.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/util/run-when-current.test.ts` covers immediate, queued, and dropped actions.

## Prior art

None found.
