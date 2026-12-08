---
pr: 14793
title: "fix(crm): drop Primary badge from email and domain rows"
date: 2026-12-08
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/components/company-domain-property.tsx"
  - "apps/web/src/features/crm/components/contact-email-editor.tsx"
  - "apps/web/src/features/crm/components/contact-email-property.test.tsx"
  - "apps/web/src/features/crm/components/contact-email-property.tsx"
  - "apps/web/src/features/crm/components/contact-email-row.tsx"
  - "apps/web/src/features/crm/components/record-value-row.tsx"
  - "apps/web/src/features/crm/core/contact.test.ts"
  - "apps/web/src/features/crm/core/contact.ts"
  - "apps/web/src/lib/i18n/locales/en/crm.ts"
  - "apps/web/tests/functional/crm-contact-email.spec.ts"
  - "apps/web/tests/functional/crm-contact-email/fixture.tsx"
  - "apps/web/tests/functional/crm-contact-email/index.html"
  - "apps/web/tests/functional/vite.config.ts"
severity: user-facing
source: written
---

# fix(crm): drop Primary badge from email and domain rows

[#14793](https://github.com/macro-inc/macro/pull/14793).

## Symptom

A person's Record details showed a **Primary** badge next to their email address even when it was their only address, crowding out longer addresses with an ellipsis. The same badge appeared in the email editor, header pill hover card, and company domain lists.

## Root cause

`RecordValueRow` and `RecordValueHoverList` unconditionally rendered a **Primary** badge on the primary value even though the server already orders both contact emails (`ORDER BY ce.email <> LOWER(BTRIM(ct.email)), ce.created_at, ce.email`) and company domains primary-first.

## Fix

Removed the **Primary** badge from `RecordValueRow` and `RecordValueHoverList`, deleted the unused `crm.primaryEmail` and `crm.primaryDomain` i18n keys, and added `orderPrimaryFirst` so the primary address always renders first even if a caller passes an unordered list. **Make primary** remains on non-primary addresses and moves the chosen address to the top while keeping focus on it.

## How it was found

User report after seeing a single long email address truncated by the Primary badge in Record details.

## Prevention

Added `apps/web/src/features/crm/components/contact-email-property.test.tsx` and `orderPrimaryFirst` / `contactEmails` tests in `apps/web/src/features/crm/core/contact.test.ts` verifying primary-first ordering with no Primary badge, plus `apps/web/tests/functional/crm-contact-email.spec.ts` verifying in a real browser that Make primary moves the address to the top and keeps focus on it.

## Prior art

- [2026-11-23 PR #11887](2026-11-23-pr11887-keep-add-email-beside-a-contact-s-addresses.md): kept Add email beside a contact's addresses in `contact-email-property.tsx`.
