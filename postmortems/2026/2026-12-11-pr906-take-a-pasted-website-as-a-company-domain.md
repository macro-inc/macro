---
pr: 906
title: "fix(crm): take a pasted website as a company domain, and word a hidden holder's domain on create as on add"
date: 2026-12-11
area: "crm"
crates: []
paths:
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/crm/components/company-domain-property.test.tsx"
  - "apps/web/src/features/crm/components/company-domain-property.tsx"
  - "apps/web/src/features/crm/components/record-value-editor.tsx"
  - "apps/web/src/features/crm/core/company.test.ts"
  - "apps/web/src/features/crm/core/company.ts"
  - "apps/web/src/features/crm/core/import-companies.ts"
  - "apps/web/src/features/crm/core/pipeline-csv.ts"
  - "apps/web/src/features/crm/core/pipeline-record.ts"
  - "apps/web/src/features/crm/queries/companies.test.tsx"
  - "apps/web/src/features/crm/queries/companies.ts"
  - "apps/web/src/features/crm/queries/pipeline-transfer.ts"
  - "apps/web/src/features/crm/views/add-pipeline-record.tsx"
  - "apps/web/src/features/crm/views/company-domain-error.test.ts"
  - "apps/web/src/features/crm/views/create-company.tsx"
  - "apps/web/src/lib/i18n/locales/en/crm.ts"
  - "docs/agent-guide/crm.md"
  - "postmortems/2026/2026-12-11-pr906-take-a-pasted-website-as-a-company-domain.md"
severity: user-facing
source: written
---

# fix(crm): take a pasted website as a company domain, and word a hidden holder's domain on create as on add

[#906](https://github.com/macro-inc/macro-internal/pull/906).

## Symptom

Pasting a website address into **Add domain** was refused after submit as a domain that "can't be added", although it named a valid domain. Nothing marked a malformed value while it was typed. Creating a company at a domain that a company the person can't see already has said "A company with this domain already exists.", while adding the same domain to a company said "A company you can’t see already has this domain."

## Root cause

The typed domain fields sent the text as typed, trimmed and lowercased, and the server accepts only a bare domain, so a URL reached it whole and came back as a bad request. The CSV import already reduced URLs and email addresses to their host, but that reader lived in the import code and the fields never used it. On create, the server answers every holder of the domain alike (visible, archived or private), and the dialog mapped that one conflict to its own sentence instead of the wording the domain editor gets from a refusal that carries the holder's name when the person can see it.

## Fix

One reader in `core/company.ts` turns a domain, website or email address into its bare domain, as the CSV import did, and says whether a value that isn't one yet could still become one or never can. The domain editor, **New company** and a pipeline's new company use it: a paste that replaces the field becomes the domain, the value is formatted when the field is left, a character no domain has is marked as typed, an unfinished value is marked once someone tries to add it, the domain editor's **Add** stays disabled until the value is a domain, and the dialogs refuse to create while the value is marked. A create refused for its domain as a bad request (a personal email provider, say) now says why instead of offering a retry. When the server refuses a create for its domain, the create mutation asks `GET /crm/companies/by-domain`, which answers only for a company the person can see, and the dialogs word the result as the domain editor does.

## How it was found

The dev walk of the private-records rollout pasted a website address into **Add domain** and created a company at a teammate's private company's domain.

## Prevention

`company.test.ts` covers the reader's URL, email and unfinished cases. `company-domain-property.test.tsx` pastes and types website addresses into the domain editor and checks what is added, the inline marking, and **Add**'s disabled state. `companies.test.tsx` checks the create mutation names a visible holder, names none for a hidden one and keeps the server's refusal when the lookup fails, and `company-domain-error.test.ts` checks the create wording matches the domain editor's.

## Prior art

- [#878](https://github.com/macro-inc/macro-internal/pull/878) worded a withheld domain holder as a company the person can't see, for adding a domain only.
- [#12767](https://github.com/macro-inc/macro/pull/12767) matched a pasted website address in a Companies search by its host, the same reduction for search.
