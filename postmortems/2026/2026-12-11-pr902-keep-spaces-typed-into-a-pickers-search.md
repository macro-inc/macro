---
pr: 902
title: "fix(property): keep spaces typed into a picker's search"
date: 2026-12-11
area: "property"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/calendar-view/components/CalendarSidebar.test.tsx"
  - "apps/web/src/features/property/README.md"
  - "apps/web/src/features/property/editors/popover/EntityEditor.test.tsx"
  - "apps/web/src/features/property/editors/selectors/EntityCreationRow.tsx"
  - "apps/web/src/features/property/editors/selectors/PropertyEntityRow.tsx"
  - "apps/web/src/features/property/editors/selectors/PropertyEntitySelector.tsx"
  - "apps/web/tests/email-e2e/harness/event-composer.ts"
  - "apps/web/tests/functional/crm-contact-company.spec.ts"
  - "apps/web/tests/functional/crm-record-privacy.spec.ts"
  - "apps/web/tests/functional/entity-picker-keys.spec.ts"
  - "apps/web/tests/functional/entity-picker-keys/fixture.tsx"
  - "apps/web/tests/functional/entity-picker-keys/index.html"
  - "apps/web/tests/functional/vite.config.ts"
severity: user-facing
source: written
---

# fix(property): keep spaces typed into a picker's search

[#902](https://github.com/macro-inc/macro-internal/pull/902).

## Symptom

Typing a two-word name into a desktop entity picker, such as a person's Add company, dropped the space: "acme corp" searched "acmecorp", so the list never narrowed and Enter took its first row. Home and End did not move the caret, and the rows had no option role for screen readers.

## Root cause

`PropertyEntitySelector` renders inside `EditorPopover`, a Kobalte dropdown menu. Its search input stopped only the keys it handled itself, so typed text bubbled to the menu content, whose typeahead cancels a Space typed within 500 ms of a letter and whose list navigation cancels Home and End. The search input was a plain textbox over unlabelled rows.

## Fix

The search input's keydown handler stops text and caret keys (printable characters without Ctrl or Meta, Home, End, the horizontal arrows, Backspace and Delete) before the menu sees them; Escape, Tab and the vertical arrows still reach it. Outside a sheet the input is a `combobox` with `aria-activedescendant` on the highlighted row, and the rows, the create row included, are `option`s of a `listbox`; `aria-selected` follows the highlight in a single-select picker and what is picked in a multi-select one. Fixing it in the selector covers every picker that uses it; `EditorPopover` still hosts other editors that guard their own keys.

## How it was found

A dev walk of the company picker during the private CRM records rollout.

## Prevention

`tests/functional/entity-picker-keys.spec.ts` mounts the selector in `EditorPopover` and types "acme corp", edits the search with Home and End, checks the listbox semantics as the arrows move, and chooses with Enter; it fails without the guard.

## Prior art

- #10354: the enclosing menu consumed the picker's arrow keys; the fix handled them on the search input, where this guard also lives.
- #468 and #430: the same menu cancelled caret keys in CRM editors it hosts; each added a per-editor guard and left `EditorPopover` unchanged.
- #13832: letters typed into a search field were taken as hotkeys by something above it, a different system with the same shape.
