---
pr: 468
title: "fix(crm): let Home, End and the vertical arrows move the caret in the email field"
date: 2026-12-09
area: "crm"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/components/contact-phones-property.tsx"
  - "apps/web/src/features/crm/components/record-value-editor.tsx"
  - "apps/web/tests/functional/crm-contact-email.spec.ts"
severity: user-facing
source: written
---

# fix(crm): let Home, End and the vertical arrows move the caret in the email field

[#468](https://github.com/macro-inc/macro-internal/pull/468).

## Symptom

In a person's Record details, Home, End and the up and down arrows did nothing in the field that adds an email address; the company's Add domain field behaved the same. Fixing a typo at the start of an address meant arrowing back one character at a time.

## Root cause

`RecordValueEditor` renders inside `EditorPopover`, a dropdown menu whose key handling takes Home, End, the vertical arrows and Page Up/Down as menu navigation and cancels them. The editor's wrapper already kept Tab from the menu, but not these keys, so the browser never moved the caret.

## Fix

The wrapper's native `keydown` handler also stops `CARET_KEYS` when they start in the field, before the menu sees them, the same guard the phone editor got in #430. The key list moved from the phone editor into `record-value-editor.tsx` so both editors share it. `EditorPopover` is unchanged; a fix there would cover every editor it hosts and is separate work.

## How it was found

Found while fixing the same keys in the phone editor (#430) and checked in the running app.

## Prevention

The browser spec `tests/functional/crm-contact-email.spec.ts` opens Add email, types an address and edits its start and end with Home, End and Shift+Home; it fails without the guard.

## Prior art

- [#430](https://github.com/macro-inc/macro-internal/pull/430) `postmortems/2026/2026-12-09-pr430-refuse-letters-and-extra-digits-in-the-phone-field-and-mark-invalid-numbers.md`: the same keys swallowed in the phone editor under the same host; fixed with this form-level guard and a keyboard browser test.
- [#10354](https://github.com/macro-inc/macro/pull/10354) `postmortems/2026/2026-11-11-pr10354-restore-arrow-navigation-in-assignee-menus.md`: an enclosing Kobalte menu consumes navigation keys before a property editor's own listeners; handle them on the field, before the menu.
