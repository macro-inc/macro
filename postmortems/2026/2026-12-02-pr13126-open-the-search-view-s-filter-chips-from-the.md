---
pr: 13126
title: "fix(search): open the Search view's filter chips from the keyboard"
date: 2026-12-02
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/filters-bar/search/search-facet-chip.test.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/search/search-facet-chip.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/search/search-filters-row.tsx"
  - "apps/web/src/features/next-soup/soup-view/filters-bar/searchable-multi-select.tsx"
  - "apps/web/src/features/next-soup/soup-view/use-soup-view-hotkeys.test.ts"
  - "docs/agent-guide/search.md"
severity: user-facing
source: backfilled
---

# fix(search): open the Search view's filter chips from the keyboard

[#13126](https://github.com/macro-inc/macro/pull/13126), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

With typed search operators off, the desktop Search view filters from a row of chips under its header. Only the Type chip could be used from the keyboard:

- **The multi-value chips were out of reach.** Tags, Status, Priority, Assignee and Created by use Kobalte's combobox trigger, which sets `tabIndex=-1` and opens only from a mouse press or a touch tap. Tab landed on the combobox's hidden input instead, which shows no focus. With a chip focused, Space or Enter only moved focus to that input, and no picker opened.
- **Enter on any chip opened a result instead.** That includes the Type chip and the clear buttons. The list's Enter hotkey runs in the document's capture phase, so it opened the highlighted result before the chip saw the key.

## Fix

- `search-facet-chip.tsx`: a `MultiValueTrigger` wraps `Combobox.Trigger` with `tabIndex={0}`, and on Enter or Space opens the combobox through its context and focuses its input. `TimezoneSelect` uses the same keyboard pattern for its combobox trigger. A click opens it the same way unless a primary pointer press came first and the click carries pointer detail. Kobalte handles those clicks: it opens on a mouse press, or on the click after a touch press. A bare click never closes an open picker. It also drops Kobalte's remembered touch pointer type, so an earlier tap can't toggle the picker shut.
- `searchable-multi-select.tsx`: a `triggerTakesFocus` prop takes the hidden `Combobox.Input` out of the Tab order. Only the Search chips pass it. The other callers' triggers still sit outside the Tab order, so that input is still their keyboard stop.
- The clear button moves focus to the chip's value button when its click has no pointer detail (`detail === 0`), which is how a keyboard press clicks a button. Clearing or picking a type rebuilds the row's chips, so `focusChipValue` finds the button again in the row afterwards, by the chip's label and a `data-chip-value` mark, instead of holding it. A pick from the Type menu uses the same lookup.
- Every button in a chip carries `data-owns-enter`, which `use-soup-view-hotkeys.ts` already honors for Search further and "N more chats". Enter and Shift+Enter are both left to the button.
- Tests: `search-facet-chip.test.tsx` covers opening with Enter and Space, the Tab order (the trigger and the hidden input), focus returning to the chip, focus after a keyboard and a mouse clear, including a Type clear and a Type pick that rebuild the row, and opening from a bare click, from a mouse or touch press (once, not toggled shut), from a bare click after a touch tap or after a press that never became a click, and a bare click on an open picker. `use-soup-view-hotkeys.test.ts` checks that the list leaves Enter and Shift+Enter to every chip button.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/soup-view/filters-bar/search/search-facet-chip.test.tsx`
- `apps/web/src/features/next-soup/soup-view/use-soup-view-hotkeys.test.ts`

## Prior art

_not recorded_
