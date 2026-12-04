---
pr: 13667
title: "fix(search): keep what you typed when Escape leaves the field"
date: 2026-12-04
area: "search"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/lib/i18n/locales/en/search-results.ts"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/searchbar-input-keys.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
  - "docs/agent-guide/search.md"
  - "postmortems/2026/2026-12-04-pr13667-keep-what-you-typed-when-escape-leaves-the-field.md"
severity: user-facing
source: written
---

# fix(search): keep what you typed when Escape leaves the field

[#13667](https://github.com/macro-inc/macro/pull/13667), merged 2026-12-04.

## Symptom

In the Search view, pressing Escape twice quickly to close the suggestions and get to the results emptied the field, and the results with it.

## Root cause

#13440 put a step between closing the suggestions and leaving the field: Escape cleared what was typed (`escapeClears`, a hotkey on the field's scope). Escape was already the key people press to close the suggestions and move on, so the press that used to leave the field now erased the search. The design treated "one thing per Escape" as safe without weighing that the cleared thing was the user's input, which no other step of the ladder touches.

## Fix

Escape in the Search field never clears: it closes open suggestions, then leaves the field for the results (the split's panel takes focus, its highlighted row unchanged), from the field or its clear button. The clear key's type excludes Escape. Clearing moved to controls that say so: the X (tooltip "Clear"), Cmd+Backspace on a Mac, and Command K's Clear search. A clear is one Lexical edit, so Cmd+Z in the field brings the search back.

## How it was found

Filed as a task after #13440 shipped; reproduced on dev while mapping what Escape does in every search field.

## Prevention

`searchbar-input-keys.test.tsx` presses Escape repeatedly with and without suggestions open and checks the text survives and the keyboard reaches the results, checks Cmd+Backspace and the X clear the whole field and Cmd+Z restores it, that Escape on the X leaves for the results, and that the clear key does nothing from the sidebar rail. Four of them fail against the old field. The clear key's type (`Exclude<ValidHotkey, 'escape'>`) stops a caller from binding Escape again.

## Prior art

- #13440 (no postmortem): added Escape-clears to this field; this PR reverses that step and keeps its named clear button.
- #10894, `postmortems/2026/2026-11-16-pr10894-move-from-list-search-fields-into-the-results-and.md`: list-header searches were built so Escape keeps the query and hands focus to the results; this PR brings Search back to that contract.
- #12591, `postmortems/2026/2026-12-01-pr12591-let-open-suggestions-take-arrows-enter-tab-and.md`: open suggestions take Escape in window capture ahead of document hotkeys; closing them stays the first step.
- #13318, `postmortems/2026/2026-12-03-pr13318-show-suggestions-closed-with-escape-again-when.md`: Escape dismissal is keyed on the edit, not the text; unchanged here.
