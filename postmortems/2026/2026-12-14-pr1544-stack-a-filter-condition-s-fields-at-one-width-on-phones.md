---
pr: 1544
title: "fix(crm): stack a filter condition's fields at one width on phones"
date: 2026-12-14
area: "crm"
crates:
  - "web"
  - "docs"
paths:
  - "apps/web/src/features/database-shared/database-view-filters.tsx"
  - "apps/web/tests/ui/database/filter-panel.browser.e2e.ts"
  - "apps/web/tests/ui/database/filter-panel.tsx"
  - "docs/agent-guide/databases.md"
  - "postmortems/2026/2026-12-14-pr1544-stack-a-filter-condition-s-fields-at-one-width-on-phones.md"
severity: user-facing
source: written
---

# fix(crm): stack a filter condition's fields at one width on phones

[#1544](https://github.com/macro-inc/macro-internal/pull/1544).

## Symptom

On a phone, a condition in the database Filter panel wrapped its property, test and value fields onto three lines at three different widths, with ragged right edges, beside an 80 px **Where** / **And** / **Or** column that narrowed all three.

## Root cause

The condition row was one `flex-wrap` line built for desktop: fixed-width selects (`w-28`, `w-36`) and a growing value field wrapped wherever they ran out of room, and the label column kept its 80 px beside them at every width. Nothing in the panel changed its layout for phones.

## Fix

Under the app's `mobile:` variant only, the label sits on its own line above the condition, the row becomes a non-wrapping column whose fields stretch to one width (as `property/editor/scalar-property-editor.tsx:225` stacks a field), and the group box and its match choice line up with the fields. A wrapping column sized its line to the widest field, so long option names pushed the value past the others until the row was made `mobile:flex-nowrap`.

## How it was found

Review of the phone screenshots from the panel's dev check, measuring each control's width; the long-option overflow was found by an independent review measuring the fixture with every option picked at 320 px.

## Prevention

`tests/ui/database/filter-panel.browser.e2e.ts` measures the fields' edges and the label's text at 320 and 390 px with every option picked, checks the list doesn't scroll sideways, and checks the row stays on one line on a computer and a touch tablet.

## Prior art

- [#12038](https://github.com/macro-inc/macro/pull/12038) (`postmortems/2026/2026-11-25-pr12038-fit-view-tabs-and-controls-on-phones.md`): phone layouts of the database page adapt by variant, not by building a second view.
- [#13583](https://github.com/macro-inc/macro/pull/13583) and [#13714](https://github.com/macro-inc/macro/pull/13714): a first phone pass missed widths until every control was measured at phone widths, which these specs now do at 320 and 390 px.
- [#14782](https://github.com/macro-inc/macro/pull/14782): a label beside multi-line fields reads wrongly; here the label moves above them.
