---
pr: 588
title: "fix(crm): keep keyboard focus on Remove while its save runs"
date: 2026-12-10
area: "crm"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/crm/components/contact-phones-property.tsx"
  - "apps/web/src/features/crm/components/contact-role-property.tsx"
  - "apps/web/src/features/crm/components/contact-linkedin-property.tsx"
  - "apps/web/src/features/crm/components/record-value-row.tsx"
  - "apps/web/tests/functional/crm-phone-picker.spec.ts"
  - "apps/web/tests/functional/crm-role-linkedin.spec.ts"
  - "apps/web/tests/functional/crm-contact-email.spec.ts"
  - "postmortems/2026/2026-12-10-pr588-keep-keyboard-focus-on-remove-while-its-save-runs.md"
severity: user-facing
source: written
---

# fix(crm): keep keyboard focus on Remove while its save runs

[#588](https://github.com/macro-inc/macro-internal/pull/588), opened 2026-12-10.

## Symptom

On desktop, pressing Enter on Remove for a person's phone, role, LinkedIn link
or email address in Record details dropped keyboard focus to the page while the
save ran. When the server refused the remove, the row and its message stayed,
but focus stayed on the page, so the next Tab started from the top.

## Root cause

Each Remove button was `disabled` while its save ran. The shared `Button`
renders that as native `disabled`, and Chromium moves focus off a focused
control the moment it becomes disabled. Re-enabling it after a refusal does not
bring focus back. The make-primary pin on email rows shares the same row
component and had the same behavior.

## Fix

Those buttons stay pressable while saving: `aria-disabled` tells assistive
technology they are unavailable, and `data-disabled` gives them the shared
Button's dimmed, no-hover look, as the agent creator's busy submit does. The
saves already ignore a press while one runs, so focus stays on Remove during
the save and after a refusal. A committed remove still moves focus to Add.

## How it was found

Reviewing the phone list's remove focus fix showed that Remove is disabled
while its save runs in all four lists, so focus fell to the page during the
save and after a refusal.

## Prevention

Functional cases in `crm-phone-picker.spec.ts`, `crm-role-linkedin.spec.ts`
and `crm-contact-email.spec.ts` press Enter on a focused Remove while the
fixture holds the save. Two frames after the saving state renders, they assert
Remove still has focus and is `aria-disabled`, then release a refusal and
assert the message and focus again. Each fails without the fix, on focus during
the save.

## Prior art

- [#581](https://github.com/macro-inc/macro-internal/pull/581)
  `postmortems/2026/2026-12-10-pr581-keep-keyboard-focus-after-removing-a-phone-number.md`:
  moved focus to Add phone after a committed remove; this change covers the
  save in flight and the refused remove.
- [#13703](https://github.com/macro-inc/macro/pull/13703)
  `postmortems/2026/2026-12-04-pr13703-keep-focus-on-the-record-after-archive-or-restore.md`:
  CRM Restore lost focus the same way, disabled while it saved and re-enabled
  without focus after a failed save.
- [#13612](https://github.com/macro-inc/macro/pull/13612)
  `postmortems/2026/2026-12-04-pr13612-keep-the-keyboard-s-place-after-book-and-show-it-on-the-times.md`:
  disabling the booking controls while sending dropped focus to the body; a
  refused booking now returns focus to the control that sent it.
