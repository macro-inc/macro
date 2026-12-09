---
pr: 275
title: "fix(crm): format non-US contact phone numbers on read-only views"
date: 2026-12-09
area: "crm"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/components/contact-phones-property.tsx"
  - "apps/web/src/features/crm/core/contact.test.ts"
  - "apps/web/src/features/crm/core/contact.ts"
  - "apps/web/src/features/crm/core/phone.test.ts"
  - "apps/web/src/features/crm/core/phone.ts"
  - "apps/web/src/features/crm/crm-entry-access.test.ts"
  - "apps/web/src/features/crm/crm-user-action.tsx"
  - "apps/web/tests/email-e2e/full-stack-crm.spec.ts"
  - "apps/web/tests/functional/crm-phone-picker.spec.ts"
  - "apps/web/tests/functional/crm-phone-picker/fixture.tsx"
severity: user-facing
source: written
---

# fix(crm): format non-US contact phone numbers on read-only views

[#275](https://github.com/macro-inc/macro-internal/pull/275).

## Symptom

On a contact, saved phone numbers outside North America rendered as raw E.164 digits in Record details, header Call chips, and person-card Call actions, while North American numbers rendered grouped and the phone editor formatted every country cleanly.

## Root cause

Read-only CRM phone surfaces rendered `phone.formatted` straight from backend `PhoneNumber::readable()`, which only groups 10-digit North American numbers and returns raw E.164 for every other country. When client-side country formatting (`libphonenumber-js/min`) was added to the phone editor, read-only surfaces were left on the server label.

## Fix

Added `formatPhoneForDisplay` in `apps/web/src/features/crm/core/phone.ts` over the editor's existing `libphonenumber-js/min` dependency, formatting recognized E.164 numbers via `formatInternational()` only when parsing preserves every stored digit verbatim and falling back to the server label or raw input otherwise. Wired Record details (`ContactPhonesList`), header Call chips (`ContactPhoneChip`), and person-card Call actions (`createCrmUserCardActions`, via a lazy dynamic import that keeps `libphonenumber-js/min` out of startup chunks) to the same helper while keeping canonical E.164 values and `tel:` links unchanged, and replaced `break-all` with `wrap-break-word` so formatted numbers wrap cleanly at spaces on narrow viewports.

## How it was found

Observed during post-merge verification of the phone editor across North American and non-US international numbers.

## Prevention

Added unit tests for `formatPhoneForDisplay` across international, trunk-like, non-geographic, unrecognized, and stray-trunk inputs (`core/phone.test.ts`), a cold-start lazy-load test in `crm-entry-access.test.ts`, and desktop and mobile read-only parity assertions across Record details and header Call chips in `tests/functional/crm-phone-picker.spec.ts`.

## Prior art

- [#14948](https://github.com/macro-inc/macro/pull/14948) `postmortems/2026/2026-12-08-pr14948-fix-phone-sheet-backdrop-dismiss-and-trunk-like-area-codes.md`: Trunk-free area codes that begin with a country's trunk prefix must preserve all digits when parsed with `libphonenumber-js/min`.
- [#14802](https://github.com/macro-inc/macro/pull/14802): Isolated `libphonenumber-js/min` to the lazy CRM record chunk (0 bytes in startup chunks) and left read-only display formatting on server `PhoneNumber::readable()` (from [#14636](https://github.com/macro-inc/macro/pull/14636)).
