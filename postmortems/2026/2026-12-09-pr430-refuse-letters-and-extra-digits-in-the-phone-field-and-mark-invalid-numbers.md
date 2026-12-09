---
pr: 430
title: "fix(crm): refuse letters and extra digits in the phone field and mark invalid numbers"
date: 2026-12-09
area: "crm"
crates:
  - "apps/web"
  - "apps/docs"
paths:
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/components/contact-phones-property.tsx"
  - "apps/web/src/features/crm/core/phone.test.ts"
  - "apps/web/src/features/crm/core/phone.ts"
  - "apps/web/src/lib/i18n/locales/en/crm.ts"
  - "apps/web/tests/functional/crm-phone-picker.spec.ts"
severity: user-facing
source: written
---

# fix(crm): refuse letters and extra digits in the phone field and mark invalid numbers

[#430](https://github.com/macro-inc/macro-internal/pull/430).

## Symptom

The Add phone editor on a person's Record details accepted letters next to a partly formatted number and any number of digits (a 15-digit number sat unformatted under +1), showed a generic placeholder instead of an example, and gave no sign a number was too short or invalid until a save failed. Home and End did nothing in the field, so a number reached with Tab (which selects it) was replaced by the next digit typed.

## Root cause

`applyPhoneInput` in `core/phone.ts` deliberately left unexpected characters in the field so the save would report them, and nothing compared the digit count with the selected country's longest number. `PhoneEditor` validated only on submit, and only with `isPossible()` through `toE164PhoneNumber`, so a number of the right length outside the country's ranges saved and nothing was marked before submit. The hosting `EditorPopover` menu treats Home, End and the vertical arrows as menu navigation and cancels them; the form already kept Tab from it, but not those keys.

## Fix

`applyPhoneInput` now drops letters, symbols and any `+` after the start, and caps national digits at the country's longest number with `validatePhoneNumberLength`: digits at the end are cut, digits inserted earlier are refused and the caret stays put. `phoneNumberProblem` returns `tooShort` or `invalid` (`isValid()` over the min metadata), which `PhoneEditor` shows under the field from the first blur (except to the country picker) or Save on, blocking Save until it clears. The placeholder is the country's example mobile number from `libphonenumber-js/mobile/examples`, imported by the editor in the lazy CRM view chunk. The form's existing keydown guard also stops Home, End, the vertical arrows and Page Up/Down that start in the number field from reaching the menu.

## How it was found

User report with screenshots of the Add phone editor.

## Prevention

Unit tests in `core/phone.test.ts` cover character filtering, the length cap (typed, pasted at the end, inserted mid-number) and validity for US, GB, DE, IN and BR; they fail on the previous module. The browser spec `tests/functional/crm-phone-picker.spec.ts` covers the placeholder, refused letters and digits with the caret, the blur and Save error states and their clearing, Enter on an invalid number, Tab, Shift+Tab and Escape, Home, End and Shift+Home in the number (failing without the guard), and the same rules in the touch sheet.

## Prior art

- [#14802](https://github.com/macro-inc/macro/pull/14802): added the phone editor and `contentTabIndex={-1}` on its popover, which removed the extra Tab stop before Save that was reported against an earlier build.
- [#14948](https://github.com/macro-inc/macro/pull/14948) `postmortems/2026/2026-12-08-pr14948-fix-phone-sheet-backdrop-dismiss-and-trunk-like-area-codes.md`: trunk-like area codes must keep every digit through `libphonenumber-js/min`; the filtering and cap here keep those regression tests passing.
- [#13751](https://github.com/macro-inc/macro/pull/13751) `postmortems/2026/2026-12-04-pr13751-restore-from-record-details-and-arrow-through-the-phone-picker.md` and [#13539](https://github.com/macro-inc/macro/pull/13539) `postmortems/2026/2026-12-04-pr13539-make-a-booking-page-s-month-one-tab-stop.md`: extra Tab stops are pinned with a keyboard browser test that counts presses, as the phone spec does.
