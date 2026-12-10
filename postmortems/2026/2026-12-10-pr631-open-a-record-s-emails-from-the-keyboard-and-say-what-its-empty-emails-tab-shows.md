---
pr: 631
title: "fix(crm): open a record's emails from the keyboard and say what its empty Emails tab shows"
date: 2026-12-10
area: "crm"
crates:
  - "apps/web"
paths:
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/views/activity.tsx"
  - "apps/web/src/features/crm/views/company-emails-section.tsx"
  - "apps/web/src/features/crm/views/contact-emails-section.tsx"
  - "apps/web/src/features/crm/views/recent-emails.tsx"
  - "apps/web/src/features/crm/views/record-associations.tsx"
  - "apps/web/src/features/crm/views/record-item-list.tsx"
  - "apps/web/src/lib/i18n/locales/en/crm-record.ts"
  - "apps/web/tests/functional/crm-record-unavailable.spec.ts"
  - "apps/web/tests/functional/crm-record-unavailable/fixture.tsx"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-10-pr631-open-a-record-s-emails-from-the-keyboard-and-say-what-its-empty-emails-tab-shows.md"
severity: user-facing
source: written
---

# fix(crm): open a record's emails from the keyboard and say what its empty Emails tab shows

[#631](https://github.com/macro-inc/macro-internal/pull/631).

## Symptom

On a company's or person's **Emails** tab, the keyboard could not reach or open
a thread. Tab from **Search emails** skipped the row and landed on the sender
link inside it, and the arrow keys and Enter did nothing. The same held for
Recent emails, Files, Calls and the Sales activity lists. Separately, a
company's empty Emails tab said only threads with its email domains would show
up there, although threads linked through the Companies or Contacts property
had shown there since linked emails landed.

## Root cause

`RecordItemList` rendered each row as a bare `ListEntity` with a click handler
and no `tabIndex`, role or key handling. The Companies and People lists get
their keys from Soup's list state and virtualizer, and the record lists never
had an equivalent. When the shared associated-record list was unified, the
rows kept only their mouse behaviour.

The empty-state description was written when the Emails tab read only the
company's domains. The feature that added property-linked threads widened the
query and left the copy as it was.

## Fix

The list's rows now form a grid on the shared `createListController` and
`useListInteractions` from `@app/components/list`, as the channel Calls tab
does: the grid is one Tab stop with `aria-activedescendant`, highlights its
first row (or the last one used) when it gets focus, and takes the shared
arrow, j/k, Home, End, Enter and Shift+Enter keys plus Space, registered on a
DOM hotkey scope of its own and enabled only while the grid itself is the
focused element. The split scope therefore keeps the record's tab arrows and
j/k record stepping whenever the grid does not have focus, and a reference
pill, link or menu button inside a row keeps its own keys. Every activation, keyboard or click, goes
through the row's existing `open`, so a row already open in another split comes
forward and Shift-click or Shift+Enter opens a new split. The company and person
empty states move into the `crmRecord` i18n namespace, with descriptions that
name domains or addresses and property links.

## How it was found

A dev walk of the CRM record pages with the keyboard.

## Prevention

`apps/web/tests/functional/crm-record-unavailable.spec.ts` adds desktop
company and person tests that tab from the search field into the Emails list,
move with the arrows, Home and End, check the grid's active row and its
highlight, open with Enter, Shift+Enter and Space, return to the same row with
Shift+Tab then Tab, open with a click and a Shift-click, and check that keys in
the search field, and arrows on a control inside a row, leave the list alone. They fail on main, where the list has no
grid and no row is reachable.

## Prior art

- [#8087](https://github.com/macro-inc/macro/pull/8087)
  `postmortems/2026/2026-10-15-pr8087-unify-associated-record-list-styling.md`:
  unified `RecordItemList`, `record-row.tsx` and `ListEntity` for the record
  lists without keyboard support, which is where this gap starts.
- [#13751](https://github.com/macro-inc/macro/pull/13751)
  `postmortems/2026/2026-12-04-pr13751-restore-from-record-details-and-arrow-through-the-phone-picker.md`:
  a CRM control with a role but no roving tabindex or arrow keys; the same
  keyboard contract is applied here.
- [#13345](https://github.com/macro-inc/macro/pull/13345)
  `postmortems/2026/2026-12-03-pr13345-let-enter-on-a-button-beside-the-list-press-it.md`:
  a list's keys must yield to a focused control beside or inside it, so the
  grid's keys act only while the grid itself has focus.
- [#8236](https://github.com/macro-inc/macro/pull/8236)
  `postmortems/2026/2026-10-18-pr8236-give-the-list-keyboard-focus-when-it-remounts.md`:
  list keyboard state must survive remounts; keyed rows keep their element
  across refreshes, and a row that is gone no longer takes keys.
- Commit `41baf2327d2` (#11973): a Shift-clicked record row opens in a new
  split; Shift+Enter matches it by opening through the same handler.
