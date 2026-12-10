---
pr: 581
title: "fix(crm): keep keyboard focus after removing a phone number"
date: 2026-12-10
area: "crm"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/crm/components/contact-phones-property.tsx"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/tests/functional/crm-phone-picker.spec.ts"
  - "postmortems/2026/2026-12-10-pr581-keep-keyboard-focus-after-removing-a-phone-number.md"
severity: user-facing
source: written
---

# fix(crm): keep keyboard focus after removing a phone number

[#581](https://github.com/macro-inc/macro-internal/pull/581), opened 2026-12-10.

## Symptom

On desktop, pressing Enter on a phone number's Remove button in Record details
removed the number but left keyboard focus on the page body. The next Tab
started from the top of the page.

## Root cause

`ContactPhonesList` sent a remove through `commit(…, false)`, which never moves
focus. The focused Remove button unmounted with its row, so the browser dropped
focus to the body. The role, LinkedIn and email lists move focus to their Add
button after a committed remove; the phone list was written without that step.

## Fix

`commit` now resolves to whether the server committed the change, and a new
`remove` focuses Add phone after a committed remove, except on touch, matching
`remove` in the role and LinkedIn lists and `run` in the email list. A refused
remove keeps the row and its message.

## How it was found

The dev walk of #561 removed a phone with the keyboard and saw focus land on
the body, while removing a role the same way focused Add role.

## Prevention

A functional case in `crm-phone-picker.spec.ts` removes a number with Enter on
Remove phone and asserts the list and that Add phone is focused. It fails
without the fix.

## Prior art

- [#569](https://github.com/macro-inc/macro-internal/pull/569)
  `postmortems/2026/2026-12-10-pr569-outline-a-phone-number-in-red-only-when-it-is-invalid.md`:
  the previous fix to this list's save handling. This change returns the save's
  outcome from the same `commit` so the remove can act on it.
- [#573](https://github.com/macro-inc/macro-internal/pull/573)
  `postmortems/2026/2026-12-10-pr573-outline-a-role-or-linkedin-link-in-red-only-when-it-is-invalid.md`:
  brought the role and LinkedIn editors in line with the phone field; this one
  brings the phone list in line with their remove focus.
