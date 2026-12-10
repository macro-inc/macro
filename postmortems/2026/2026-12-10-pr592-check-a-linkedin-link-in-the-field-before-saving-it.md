---
pr: 592
title: "fix(crm): check a LinkedIn link in the field before saving it"
date: 2026-12-10
area: "crm"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/crm/core/contact.ts"
  - "apps/web/src/features/crm/core/contact.test.ts"
  - "apps/web/src/features/crm/components/contact-linkedin-property.tsx"
  - "apps/web/tests/functional/crm-role-linkedin.spec.ts"
  - "apps/web/tests/functional/crm-role-linkedin/fixture.tsx"
  - "apps/web/src/features/crm/README.md"
  - "docs/agent-guide/crm.md"
  - "apps/docs/product/crm.mdx"
  - "postmortems/2026/2026-12-10-pr592-check-a-linkedin-link-in-the-field-before-saving-it.md"
severity: user-facing
source: written
---

# fix(crm): check a LinkedIn link in the field before saving it

[#592](https://github.com/macro-inc/macro-internal/pull/592), opened 2026-12-10.

## Symptom

A person's LinkedIn field took any text and sent it on Save. A company page,
another site or an empty field was only refused by the server afterwards.
Pasted spaces stayed in the link. On desktop, Tab, Home and End in the field
went to the hosting menu instead of moving between the field and Save or the
caret.

## Root cause

The phone field checks its value in the browser, but the LinkedIn editor was
left relying on the server's rule (`linkedin_profile_url`). It had no length
cap and no handler keeping Tab and the caret keys from the menu that hosts the
editor on desktop.

## Fix

`linkedinProfileUrl` in `core/contact.ts` copies the server's rule and is
tested with the server's cases. The editor applies it from the first blur or
Save on, as the phone field does: an invalid link is marked under the field and
Save sends nothing until it is fixed. Spaces and zero-width characters are
dropped as they are typed or pasted, the field stops at the server's 2048 characters, and Tab and
`CARET_KEYS` stay in the field, as in `PhoneEditor` and `RecordValueEditor`.

## How it was found

Holding the CRM person fields to the phone field's standard (block bad values
in the field, cap the length, never send an invalid value) showed the LinkedIn
field still sent whatever was typed.

## Prevention

`contact.test.ts` runs the server's accept and refuse cases against the client
copy, so a change to either side shows up as a mismatch. Functional cases in
`crm-role-linkedin.spec.ts` check that an invalid or empty link is marked and
never reaches the save, that spaces are dropped with the caret kept, and that
Home, End and Tab work in the field; each fails without the fix.

## Prior art

- [#430](https://github.com/macro-inc/macro-internal/pull/430)
  `postmortems/2026/2026-12-09-pr430-refuse-letters-and-extra-digits-in-the-phone-field-and-mark-invalid-numbers.md`:
  the phone field's inline checks; this change gives the LinkedIn field the
  same timing and Save behavior.
- [#573](https://github.com/macro-inc/macro-internal/pull/573)
  `postmortems/2026/2026-12-10-pr573-outline-a-role-or-linkedin-link-in-red-only-when-it-is-invalid.md`:
  outlined a link the server refused; the field now catches the same links
  before they are sent.
