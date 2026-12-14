---
pr: 1432
title: "fix(crm): keep Add deal's company list on a phone's screen and its short names whole"
date: 2026-12-14
area: "crm"
crates:
  - "web"
  - "docs"
paths:
  - "apps/web/src/features/crm/components/record-search.tsx"
  - "apps/web/src/features/crm/views/add-pipeline-record.tsx"
  - "apps/web/tests/ui/database/record-search.browser.e2e.ts"
  - "apps/web/tests/ui/database/record-search.html"
  - "apps/web/tests/ui/database/record-search.tsx"
  - "apps/web/tests/ui/database/vite.config.ts"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-14-pr1432-keep-add-deal-s-company-list-on-a-phone-s-screen-and-its-short-names-whole.md"
severity: user-facing
source: written
---

# fix(crm): keep Add deal's company list on a phone's screen and its short names whole

[#1432](https://github.com/macro-inc/macro-internal/pull/1432).

## Symptom

- On a phone, Add deal's company search list ran off the right edge of the screen: 796 px wide on a 390 px screen. That hid the websites and the end of long names.
- On phone and desktop, a short company name beside a long website was cut, both in the list and in the chosen company's row, while the website kept its room.

## Root cause

- The list uses Kobalte's `sameWidth`, which sets the popup's width to the field's. Kobalte's positioner also has `min-width: max-content`, so the list grows to its widest row whatever the field's width, and nothing capped it at the screen.
- The detail beside the name had `shrink-[2]`. Flex shrinks each item by its width times its factor, so a long detail still took part of the cut from a short name.

## Fix

- The list's content is capped at `min(available width, 100vw - 1rem)`, the cap `Popover` uses. On a phone it stops at the screen's edge. On desktop it still grows past the field to fit its rows, as before.
- In the search rows and the chosen record, the detail is `flex-1 basis-0`. It takes only the room the name leaves, so a short name stays whole and a long one is cut only once its detail is gone.
- The chosen record's row moves beside the search rows in `record-search.tsx`, so both follow one rule and a fixture can render it.

## How it was found

The dev check of #1423 opened Add deal at phone and desktop widths beside New contact, whose picker #1423 had just fixed.

## Prevention

A database browser fixture renders the search and two chosen rows (a long name, and a short name beside a long website) in Add deal's field boxes inside the production `Dialog`, at 390 and 1280 px. The spec checks three things:

- The list stays on screen and is at least as wide as the field.
- A short name stays whole in the list and in the chosen row.
- A name is cut only once its detail is gone.

With main's classes, three of its four cases fail. The desktop list case passes on both, because desktop is unchanged by design.

## Prior art

- [#1423](https://github.com/macro-inc/macro-internal/pull/1423): the same `shrink-[2]` detail cut a short name in New contact's picker, and `flex-1 basis-0` on the detail fixed it. This applies that rule to Add deal's search.
- [#1422](https://github.com/macro-inc/macro-internal/pull/1422): New contact's picker ran past a phone's screen because a flex item keeps its content width. Every box between a row and the screen needs a bound, and a browser spec at 390 px catches what a unit test can't.
- [macro-inc/macro#5825](https://github.com/macro-inc/macro/pull/5825): a popover with a fixed width cut long names. It was widened and capped by the viewport, the same cap this list now uses.
