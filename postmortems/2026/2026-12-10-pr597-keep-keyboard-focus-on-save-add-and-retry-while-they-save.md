---
pr: 597
title: "fix(crm): keep keyboard focus on Save, Add and Retry while they save"
date: 2026-12-10
area: "crm"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/crm/components/contact-phones-property.tsx"
  - "apps/web/src/features/crm/components/contact-role-property.tsx"
  - "apps/web/src/features/crm/components/contact-linkedin-property.tsx"
  - "apps/web/src/features/crm/components/record-value-editor.tsx"
  - "apps/web/src/features/crm/components/contact-company-property.tsx"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/tests/functional/crm-phone-picker.spec.ts"
  - "apps/web/tests/functional/crm-phone-picker/fixture.tsx"
  - "apps/web/tests/functional/crm-role-linkedin.spec.ts"
  - "apps/web/tests/functional/crm-contact-email.spec.ts"
  - "apps/web/tests/functional/crm-contact-email/fixture.tsx"
  - "postmortems/2026/2026-12-10-pr597-keep-keyboard-focus-on-save-add-and-retry-while-they-save.md"
severity: user-facing
source: written
---

# fix(crm): keep keyboard focus on Save, Add and Retry while they save

[#597](https://github.com/macro-inc/macro-internal/pull/597), opened 2026-12-10.

## Symptom

Pressing Save in a person's phone, role or LinkedIn editor, Add in the email
or company domain editor, or Retry in the company editor with the keyboard
dropped focus to the page while the save ran. After a refusal focus stayed
there, so the next key went nowhere and the person had to find the editor
again.

## Root cause

Each button was `disabled` while its save ran, and Chromium moves focus off a
focused control that becomes disabled. Retry also left the page as soon as its
retry started, because the save clears the error that shows it.

## Fix

The buttons stay pressable while saving and carry `aria-disabled` and
`data-disabled` instead, as Remove does since #588; the shared Button styles
`data-disabled` like `disabled`. Every save already ignores a press while one
runs, and the phone editor now returns before its checks when a save is
running. Retry stays on the page while its own retry runs.

## How it was found

Writing the #588 tests showed the same `disabled` pattern on the editors'
submit buttons.

## Prevention

Functional tests in `crm-phone-picker.spec.ts`, `crm-role-linkedin.spec.ts`
and `crm-contact-email.spec.ts` hold a refused save and check that Save or Add
keeps focus while it runs and after the refusal; each fails on main. Two more
press Save and Enter again during a held save and check that only one save is
sent. The CRM README states the rule: saving controls take `aria-disabled`, not
`disabled`.

## Prior art

- [#588](https://github.com/macro-inc/macro-internal/pull/588)
  `postmortems/2026/2026-12-10-pr588-keep-keyboard-focus-on-remove-while-its-save-runs.md`:
  the same fix for the Remove buttons; this change extends it to the editors'
  submit buttons.
- [#581](https://github.com/macro-inc/macro-internal/pull/581)
  `postmortems/2026/2026-12-10-pr581-keep-keyboard-focus-after-removing-a-phone-number.md`:
  where focus goes after a removal; this change covers where it stays during
  a save.
