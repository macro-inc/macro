---
pr: 12149
title: "fix(search): show the Search field's operator suggestions over the header"
date: 2026-11-25
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/filters-bar/search-operator-suggestions.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/soup-view-search-bar.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.mount.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.tsx"
  - "apps/web/src/features/next-soup/soup-view/soup-view.tsx"
  - "apps/web/src/features/universal-input/browser-test/contact-directory-fixture.ts"
  - "apps/web/src/features/universal-input/browser-test/fixture.tsx"
  - "apps/web/src/features/universal-input/browser-test/global-search.browser.e2e.ts"
  - "apps/web/src/features/universal-input/browser-test/operator-suggestions.browser.e2e.ts"
severity: user-facing
source: backfilled
---

# fix(search): show the Search field's operator suggestions over the header

[#12149](https://github.com/macro-inc/macro/pull/12149), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The Search view's operator suggestion rows were rendered inside the split header, which clips what overflows it. So they never showed. A click where a row should be opened the search result beneath, and ArrowDown and Enter could write an operator nobody could see.

In the Search view the rows now render in a portal, pinned under the field and following it as the field resizes or the page scrolls. This is opt-in through `floatingSuggestions`. Elsewhere, such as the universal input inside the Cmd+K dialog, the rows stay inline: nothing clips them there, and a portal to the body would sit under the modal's overlay. `SearchOperatorSuggestions` no longer positions itself.

Also in this PR:
- Typing only an operator that is still incomplete (`type:`) showed "No results for 'type:'" even though nothing was searched. The view now shows its empty-field state while the search is still waiting for input.
- A channel or call search that sets only a sender (`type:channel from:me`) listed every channel. Operators alone list through the feed, which can't check who sent a channel's messages or spoke on a call. A sender with no word beside it now shows the empty Search state until a word is typed, as the universal input already does.
- New browser test (`operator-suggestions.browser.e2e.ts`): the field sits in a header that clips like a split header. The test asserts a row is inside the viewport and is the topmost element at its own center. It then picks a row by click and by ArrowDown and Enter, and checks the result beneath was never opened. A second case checks a row can be clicked inside the Cmd+K dialog.
- The universal input's browser fixture failed to load on main. Its contacts stand-in lacked `fetchContactNamedPeople`, which the contacts directory imports since the named-people search change, so the stand-in now exports it.
- With that fixture loading again, two global search tests were stale; both now pass.
  - The From picker is multi-select and stays open after a pick, so the test closes it with Escape, as the unresolved-person test already does.
  - The Assignee chip names people through the auth name service, which the fixture doesn't serve, so it can show the address. The test now checks the chip names Julia either way, and still checks her id is searched.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/soup-view/soup-view-context.mount.test.tsx`
- `apps/web/src/features/universal-input/browser-test/contact-directory-fixture.ts`
- `apps/web/src/features/universal-input/browser-test/fixture.tsx`
- `apps/web/src/features/universal-input/browser-test/global-search.browser.e2e.ts`
- `apps/web/src/features/universal-input/browser-test/operator-suggestions.browser.e2e.ts`

## Prior art

_not recorded_
