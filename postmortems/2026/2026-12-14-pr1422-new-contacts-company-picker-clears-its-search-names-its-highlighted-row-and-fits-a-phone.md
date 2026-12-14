---
pr: 1422
title: "fix(crm): New contact's company picker clears its search, names its highlighted row, and fits a phone"
date: 2026-12-14
area: "crm"
crates:
  - "web"
  - "docs"
paths:
  - "apps/web/src/features/crm/components/company-select.test.tsx"
  - "apps/web/src/features/crm/components/company-select.tsx"
  - "apps/web/tests/ui/database/company-select.browser.e2e.ts"
  - "apps/web/tests/ui/database/company-select.html"
  - "apps/web/tests/ui/database/company-select.tsx"
  - "apps/web/tests/ui/database/vite.config.ts"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-14-pr1422-new-contacts-company-picker-clears-its-search-names-its-highlighted-row-and-fits-a-phone.md"
severity: user-facing
source: written
---

# fix(crm): New contact's company picker clears its search, names its highlighted row, and fits a phone

[#1422](https://github.com/macro-inc/macro-internal/pull/1422).

## Symptom

New contact's company picker had three defects:

- Picking the company that was already chosen closed the list but kept the typed search. The next open showed the old text and only its matches.
- After typing, the search box's `aria-activedescendant` named an option id no longer in the page, so screen readers announced nothing for the highlighted row.
- On a 390 px phone, a long chosen name with its domain made the picker wider than its row (382 px wide, running to 415 px), so its caret was off screen.

## Root cause

- Kobalte resets its input text only when the selection changes. `allowDuplicateSelectionEvents` lets a repeat pick close the list without changing the selection, so the picker's own search signal cleared while Kobalte's input kept the text.
- The server's matches arrive after the first highlight. They give Kobalte new option objects, so virtua remounts every row, and each remount generates a new item id. Kobalte computes the active descendant with a DOM query that runs only when the highlighted key changes, and the key stayed the same. Rows virtua unmounted while scrolling had the same problem.
- The combobox root is a flex item with the default `min-width: auto`, so it could not shrink below the trigger's full text width, even though the trigger and its texts were set to truncate.

## Fix

- Closing the list resets Kobalte's input value as well as the picker's search signal.
- Rows take their ids from their company. The search box computes `aria-activedescendant` from the highlighted key and the filtered collection, and the highlighted row stays mounted with virtua's `keepMounted`.
- The combobox root gets `min-w-0`. The trigger's domain shrinks twice as fast as the name, as in the list rows.

## How it was found

A dev walk of the change that made Enter pick the first match in this picker found all three: the repeat pick and the off-screen caret by using the picker on desktop and at 390 px, and the stale active option by comparing the search box's `aria-activedescendant` with the option ids in the page.

## Prevention

- Unit tests for the repeat pick, the active option after the server's matches arrive, and the highlighted row while the list scrolls. All three fail on main.
- A Playwright spec in the database browser harness measures the picker in New contact's properties row at 390 px and 1280 px. The phone case fails without the layout change.

## Prior art

- [#879](https://github.com/macro-inc/macro-internal/pull/879) and [#403](https://github.com/macro-inc/macro-internal/pull/403): Kobalte's own updates overwrite the input value and the focused key, so act after them or through the combobox context. Here the close handler resets the input through the context.
- [#927](https://github.com/macro-inc/macro-internal/pull/927): it assumed Kobalte clears the search on close, which holds only when the selection changes.
- [#991](https://github.com/macro-inc/macro-internal/pull/991) and [#1062](https://github.com/macro-inc/macro-internal/pull/1062): `aria-activedescendant` needs ids that are unique and stable, made from a `createUniqueId` prefix and a row key, as done here.
- [#1153](https://github.com/macro-inc/macro-internal/pull/1153): at phone width every flex parent between the row and the text needs `min-w-0`. It was tested with a browser spec at 390 px, as done here.
