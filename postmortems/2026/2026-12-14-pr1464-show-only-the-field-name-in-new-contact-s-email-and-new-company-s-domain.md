---
pr: 1464
title: "fix(crm): show only the field name in New contact's Email and New company's Domain"
date: 2026-12-14
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/views/create-company.tsx"
  - "apps/web/src/features/crm/views/create-contact.tsx"
  - "apps/web/src/lib/i18n/locales/en/crm.ts"
  - "postmortems/2026/2026-12-14-pr1464-show-only-the-field-name-in-new-contact-s-email-and-new-company-s-domain.md"
severity: user-facing
source: written
---

# fix(crm): show only the field name in New contact's Email and New company's Domain

[#1464](https://github.com/macro-inc/macro-internal/pull/1464).

## Symptom

New contact's Email field read "Email, like jane@example.com" and New
company's Domain field read "Domain, like acme.com" before anything was
typed: a field name and an example in one placeholder.

## Root cause

Both placeholders came in with the other optional fields' "name, like
example" wording, and only Role and LinkedIn had been trimmed since.

## Fix

The placeholders reuse `crm.email` and `crm.domain`, the labels that already
name those inputs, and the two example keys are deleted. The messages for an
invalid email or domain keep their examples.

## How it was found

Found while changing Role and LinkedIn the same way in #1457.

## Prevention

None added: unit tests may not assert copy (FE-55). No create dialog field
pairs its name with an example any more.

## Prior art

- #1457: Role and LinkedIn got the same change (field name only, example
  keys deleted).
- Commit 4fdf9129537: shortened LinkedIn's long placeholder after it was cut
  off on a phone.
