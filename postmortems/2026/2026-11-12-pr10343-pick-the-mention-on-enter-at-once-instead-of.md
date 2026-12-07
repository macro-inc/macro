---
pr: 10343
title: "fix(mentions): pick the mention on Enter at once instead of deferring it"
date: 2026-11-12
area: "mentions"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/CommandMenu.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.tsx"
  - "apps/web/src/lib/core/util/debounce.ts"
  - "apps/web/src/lib/core/util/run-when-current.test.ts"
  - "apps/web/src/lib/core/util/run-when-current.ts"
severity: user-facing
source: enriched
---

# fix(mentions): pick the mention on Enter at once instead of deferring it

[#10343](https://github.com/macro-inc/macro/pull/10343), merged 2026-11-12.

## Symptom

Pressing Enter while mention results were catching up could leave literal text instead of inserting the mention.

## Root cause

`createRunWhenCurrent` deferred selection until the debounced query updated. Continued typing could close the menu before the queued selection ran.

## Fix

`debounce.ts` adds `flushableDebouncedDependent`. `MentionsMenu.tsx` and `CommandMenu.tsx` flush the typed query and select immediately on the relevant Enter shortcuts.

## How it was found

An external chat composer functional test failed to insert a participant mention on main.

## Prevention

`MentionsMenu.test.tsx` checks immediate selection when Enter is pressed inside the debounce window.

## Prior art

- [#10291](https://github.com/macro-inc/macro/pull/10291): Earlier fix to make Enter act on the current command-menu query.
