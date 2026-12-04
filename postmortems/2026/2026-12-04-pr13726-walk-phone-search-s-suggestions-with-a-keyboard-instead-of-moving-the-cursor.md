---
pr: 13726
title: "fix(search): walk phone Search's suggestions with a keyboard instead of moving the cursor"
date: 2026-12-04
area: "search"
crates:
  - "web"
  - "docs"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/command/mobile/MobileSearchResults.tsx"
  - "apps/web/src/features/command/mobile/MobileSearchStarters.test.tsx"
  - "apps/web/src/features/command/mobile/MobileSearchStarters.tsx"
  - "apps/web/src/features/universal-input/browser-test/mobile-input.browser.e2e.ts"
  - "docs/agent-guide/search.md"
severity: user-facing
source: written
---

# fix(search): walk phone Search's suggestions with a keyboard instead of moving the cursor

[#13726](https://github.com/macro-inc/macro/pull/13726), merged 2026-12-04.

## Symptom

On a phone or tablet with a hardware keyboard, typing an operator such as `type:` or `newer_than:` in Search's field ("Search or create") listed its suggestions, but ArrowUp moved the cursor to the start of the field and highlighted nothing. No key moved through the rows, and Enter ran the search instead of taking a row.

## Root cause

The phone's suggestion rows (`MobileSearchSuggestionRows`) rendered `SearchOperatorSuggestions` with `active={-1}` and the date spans with `aria-selected={false}`: they were built for taps only. The field (`MobileSearchInput`) sits in the dock, apart from the rows, and handles only the keyboard's Search key (#12620). Nothing took the arrows, so the textarea moved its caret. Desktop Search and Mail had the same symptom with a different cause, a key handler that treated "no row highlighted" as not its key (#13651, #13676).

## Fix

`createMobileSearchSuggestions` keeps the highlighted row with the edit it was highlighted in, as the desktop field does, and walks the operator rows and then the date spans with Mail's `moveSuggestionHighlight`. ArrowUp from the field takes the last row, Enter and Tab take the highlighted one, and arrows with a modifier stay the field's. With none highlighted, Enter still runs the search, since a hardware Enter and the on-screen Search key can't be told apart. The rows read the keys on the window in capture, the way desktop's rows do, and act only for keys from the current field of the Search in front: the dock mounts a new field when a covered Search comes back, while the Search pane stays mounted behind. Focus arriving or leaving clears the highlight.

## How it was found

Found in the dev check of #13651 with touch emulation and keys: on dev's phone Search, `type:` listed 8 rows and ArrowUp moved the caret from 5 to 0; `newer_than:` listed 4 spans and moved it from 11 to 0. An independent review of the first version found that binding the key listener to the field element broke after a covered Search returned, and that keying the highlight by the query text brought it back after a typed letter was deleted.

## Prevention

`mobile-input.browser.e2e.ts` checks on the phone and tablet layouts that ArrowUp highlights the last row and leaves the caret, Shift+ArrowUp stays the field's, focus leaving starts over, Enter picks the highlighted row without running a search, and a date operator's spans are walked the same way. It fails on the previous component at the first ArrowUp. `MobileSearchStarters.test.tsx` checks the rule itself, including an edit that brings the same text back and keys from a composing input method.

## Prior art

- [#13651](https://github.com/macro-inc/macro/pull/13651): ArrowUp highlights the last suggestion in desktop Search, Command K and channel find; the rule this follows.
- [#13676](https://github.com/macro-inc/macro/pull/13676): the same rule in Mail's field and its phone page, through the `moveSuggestionHighlight` reused here.
- [#12591](https://github.com/macro-inc/macro/pull/12591): open suggestions take their keys on the window in capture, ahead of document hotkeys; the phone rows read them the same way.
- [#12620](https://github.com/macro-inc/macro/pull/12620): the phone field runs the search on the keyboard's Search key, which Enter with no row highlighted keeps doing.
- [#13068](https://github.com/macro-inc/macro/pull/13068) and [#13691](https://github.com/macro-inc/macro/pull/13691): the highlighted suggestion is scrolled into view, which the phone list now gets too.
- [#7579](https://github.com/macro-inc/macro/pull/7579): an initial ArrowUp selects the last option rather than wrapping from -1.
