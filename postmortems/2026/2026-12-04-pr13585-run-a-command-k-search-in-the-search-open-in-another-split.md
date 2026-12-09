---
pr: 13585
title: "fix(search): run a Command K search in the Search open in another split"
date: 2026-12-04
area: "search"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/components/app/split-layout/layoutManager.ts"
  - "apps/web/src/components/app/split-layout/tests/fixtures.ts"
  - "apps/web/src/components/app/split-layout/tests/split-placement.test.ts"
  - "apps/web/src/features/command/CommandMenu.tsx"
  - "apps/web/src/features/command/destination-takes-keyboard.test.ts"
  - "apps/web/src/features/command/destination-takes-keyboard.ts"
  - "apps/web/src/features/command/open-command-result.test.ts"
  - "apps/web/src/features/command/state.test.ts"
  - "apps/web/src/features/command/state.ts"
  - "apps/web/src/features/next-soup/open-search.test.ts"
  - "apps/web/src/features/next-soup/open-search.ts"
  - "apps/web/src/features/universal-input/actions.test.ts"
  - "apps/web/src/features/universal-input/actions.ts"
  - "apps/web/src/features/universal-input/context/input-session.ts"
  - "apps/web/src/features/universal-input/core/input.ts"
  - "apps/web/src/features/universal-input/universal-input.tsx"
  - "docs/agent-guide/navigation.md"
  - "docs/agent-guide/search.md"
  - "postmortems/2026/2026-12-04-pr13585-run-a-command-k-search-in-the-search-open-in-another-split.md"
severity: user-facing
source: written
---

# fix(search): run a Command K search in the Search open in another split

[#13585](https://github.com/macro-inc/macro/pull/13585), merged 2026-12-04.

## Symptom

With Search open in another split, Command K's Search for row (and Search
Macro) did nothing visible, and with three splits open Shift did nothing
either. Once the search reached the open Search, and after Go to Search brought
it forward, the keyboard stayed in the split Command K was opened from.

## Root cause

`createGlobalSearchOpener` asked to put Search in the focused split with
`allowDuplicate`, but the router hands a visit to the split that already shows
Search, so the query never reached it. Shift asked for a duplicate even when no
new split fit, which ended the same way. Closing Command K then focused again
whatever had focus before it opened (`createControlledOpenSignal`'s return,
plus the dialog's own for command rows), after the search or Go to Search had
moved focus to the Search split. A search submitted from Command K's input
closes the menu the same way before it opens Search.

## Fix

The opener lets the open Search be reused and applies the search there. A
Search whose view has not registered yet gets it as a new entry. Shift counts
as a duplicate only when another split fits where it opens: the router checks
that after placing an Option+Shift click below its source
(`duplicateWhenRoom`). `CommandState.close` takes
`returnFocus: false`, which Command K passes for the rows that give the
keyboard to where they lead, a search and Go to Search
(`destinationTakesKeyboard`), and for an input submission whose result says it
takes the keyboard (`takesKeyboard`, set by the search result).

## How it was found

Found while verifying #13500 on its preview with Search open beside other
splits, then the keyboard cases while verifying this PR and #13500 on dev.

## Prevention

`open-search.test.ts` covers the reuse, the unregistered view, and Shift
asking for a second Search only where it fits; `split-placement.test.ts` covers
the router opening it below on Option+Shift and reusing the open one without
room. `state.test.ts` covers closing without the focus return,
`destination-takes-keyboard.test.ts` covers which rows keep the keyboard where
they lead, and `actions.test.ts` covers the search result taking the keyboard.
Each fails without its change.

## Prior art

- #13500 made Search's openers bring an open Search forward. That is the case
  Command K's search and Go to Search had to follow.
- #8586 focuses a split's new content after a Command K jump. Command K's close
  return then undid that for a split other than the one it was opened from.
- #221 made `createControlledOpenSignal` save focus before opening, so that it
  can return focus on close.
- #1886 added `allowDuplicate` for callers that need a second split of the same
  content; the router still sends other visits to the open one.
