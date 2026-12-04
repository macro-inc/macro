---
pr: 2732
title: "fix(search): blur soup search on ArrowDown to navigate results"
date: 2026-04-21
area: "search"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
severity: user-facing
source: backfilled
---

# fix(search): blur soup search on ArrowDown to navigate results

[#2732](https://github.com/macro-inc/macro/pull/2732), merged 2026-04-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- ArrowDown in the soup search bar now blurs the editor so focus can move into the results list.
- Previously the wrapper div's `onKeyDown` never fired because `MarkdownShell` calls `e.stopPropagation()` on its own wrapper. Fixed by hooking Lexical's `KEY_ARROW_DOWN_COMMAND` — same pattern as the Tab fix in #2730.
- The mention-menu bailout is preserved so ArrowDown still navigates mention items while the `@` menu is open.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
