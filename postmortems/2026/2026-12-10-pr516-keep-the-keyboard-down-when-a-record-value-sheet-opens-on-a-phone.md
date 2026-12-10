---
pr: 516
title: "fix(crm): keep the keyboard down when a record's value sheet opens on a phone"
date: 2026-12-10
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/components/contact-email-property.tsx"
  - "apps/web/tests/functional/crm-contact-email.spec.ts"
  - "apps/web/tests/functional/crm-record-unavailable.spec.ts"
  - "postmortems/2026/2026-12-10-pr516-keep-the-keyboard-down-when-a-record-value-sheet-opens-on-a-phone.md"
severity: user-facing
source: written
---

# fix(crm): keep the keyboard down when a record's value sheet opens on a phone

[#516](https://github.com/macro-inc/macro-internal/pull/516).

## Symptom

On a phone, tapping a company's domain pill (or a person's email, phone,
LinkedIn or role) opened its sheet with the add field focused, so the
on-screen keyboard rose over the listed values before anyone tapped the field.

## Root cause

The record editors already skip focusing their field on touch
(`useSearchInputFocus(input, () => !isTouchDevice())`). On touch,
`ValueEditor` renders the shared `Dialog`, which is a `MobileDrawer` on phones,
and the drawer's `focusSheetOverItsFirstRow` keeps focus on a sheet's first tab
stop when that stop is a text field. In these sheets that stop is the add
field, so the drawer focused it anyway. On touch tablets the centred Kobalte
dialog's first-tabbable autofocus did the same.

## Fix

`ValueEditor`'s touch `Dialog` names its own initial focus through
`onOpenAutoFocus` (the drawer's `onInitialFocus`): it prevents the default and
focuses the sheet itself, as the drawer does for sheets without a field first.
The desktop popover is unchanged and still lands in the field.

## How it was found

A phone walk of company records on dev.

## Prevention

`crm-record-unavailable.spec.ts` opens a phone company's Domains sheet from its
header pill, and `crm-contact-email.spec.ts` opens the email and domain sheets
from a listed value and from Add. Each expects the sheet focused and its field
not. All three fail against the previous editor.

## Prior art

- [#9251](https://github.com/macro-inc/macro/pull/9251)
  (`postmortems/2026/2026-11-02-pr9251-open-sheets-without-a-focus-ring-on-their-first.md`):
  added `focusSheetOverItsFirstRow`, keeping a first text field focused for
  search and name sheets, with `onInitialFocus` as the opt-out used here.
- [#7804](https://github.com/macro-inc/macro/pull/7804)
  (`postmortems/2026/2026-10-12-pr7804-focus-the-name-field-when-the-api-key-and-new-tag.md`):
  the opposite case on desktop, choosing the target with `onOpenAutoFocus` and
  `preventDefault` because the default first-tabbable focus wins.
