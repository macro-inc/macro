---
pr: 569
title: "fix(crm): outline a phone number in red only when it is invalid"
date: 2026-12-10
area: "crm"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/crm/components/contact-phones-property.tsx"
  - "apps/web/src/features/crm/views/contact-properties.tsx"
  - "apps/web/tests/functional/crm-phone-picker.spec.ts"
  - "apps/web/tests/functional/crm-phone-picker/fixture.tsx"
  - "postmortems/2026/2026-12-10-pr569-outline-a-phone-number-in-red-only-when-it-is-invalid.md"
severity: user-facing
source: written
---

# fix(crm): outline a phone number in red only when it is invalid

[#569](https://github.com/macro-inc/macro-internal/pull/569), opened 2026-12-10.

## Symptom

When a phone save was refused for a reason other than the number (lost access,
a server error, or phone numbers being unavailable), the phone field outlined
the typed number in red and marked it invalid. The message under it said to try
again, but the field said the number was wrong.

## Root cause

`PhoneEditor` set `aria-invalid` (which the shared `Input` draws as a red
outline) from any error, and `ContactPhonesList` passed every refused save to
it as a plain message, so the editor couldn't tell a bad number from any other
refusal.

## Fix

`ContactPhonesList` asks its caller whether a refused save was about the value
(`invalidValue`; for the phone field, a 400). It keeps that with the message,
and the editor outlines the number only for local checks (too short or
invalid) or a refusal about the value, as the CRM create forms mark only
validation errors. The "number changed" conflict isn't marked invalid. The
typed number stays in the field on any refusal.

## How it was found

While verifying #561 in a browser fixture, a phone save refused because phone
numbers were unavailable showed "Could not save this change. Try again." under
a red-outlined number.

## Prevention

A functional case in `crm-phone-picker.spec.ts` refuses a save with a server
error, a 403 and a 400 through the fixture's `?refuse=<code>`. It asserts the
message, that only the 400 marks the number invalid, and that the number stays.
It fails without the fix.

## Prior art

- [#430](https://github.com/macro-inc/macro-internal/pull/430)
  `postmortems/2026/2026-12-09-pr430-refuse-letters-and-extra-digits-in-the-phone-field-and-mark-invalid-numbers.md`:
  added the invalid mark for numbers that fail local checks. This change keeps
  that mark and stops it for refusals that aren't about the number.
- [#561](https://github.com/macro-inc/macro-internal/pull/561)
  `postmortems/2026/2026-12-10-pr561-ask-for-a-retry-when-the-phone-rollout-flag-can-t-be-read.md`:
  stopped rollout refusals from reading as a lost record. The red outline was
  the remaining sign that the number was at fault.
