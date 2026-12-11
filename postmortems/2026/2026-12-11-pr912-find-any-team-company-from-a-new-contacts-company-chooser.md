---
pr: 912
title: "fix(crm): find any team company from a new contact's company chooser"
date: 2026-12-11
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/components/company-select.tsx"
  - "apps/web/src/features/crm/components/company-select.test.tsx"
  - "apps/web/src/features/crm/components/virtual-list-layout.ts"
  - "apps/web/src/features/crm/core/record-search.ts"
  - "apps/web/src/features/crm/views/company-select-search.ts"
  - "apps/web/src/features/crm/views/create-contact.tsx"
  - "apps/web/src/features/crm/views/create-contact.test.tsx"
  - "apps/web/src/features/crm/views/add-pipeline-record.tsx"
  - "apps/web/src/features/crm/views/add-pipeline-record.test.tsx"
  - "apps/web/src/features/crm/views/use-crm.ts"
  - "apps/web/src/lib/i18n/locales/en/crm.ts"
  - "apps/docs/product/crm.mdx"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: written
---

# fix(crm): find any team company from a new contact's company chooser

[#912](https://github.com/macro-inc/macro-internal/pull/912).

## Symptom

In **New contact**, and in a contact pipeline's new-contact fields, the company chooser answered "No companies match" for a team company that existed and that the Companies search found. Typed words also had to appear in the name's order: "Delta 9306" missed "9306 Delta".

## Root cause

`CompanySelect` filtered only the companies its caller passed, and both callers passed the Quick Access feed (`useQuickAccessCrmCompaniesQuery`). That feed holds at most 500 companies, the most recently viewed or updated; the dev team had about 2,900 visible ones. The local filter was a substring match over name or domain, so word order mattered. The merge dialog had met the same limit and added the server's company search; the chooser never did.

## Fix

`CompanySelect` takes an optional `search` source. While a search is typed it lists the search service's matches (`CrmContext.createCompanySearch`, the merge dialog's search) after the Quick Access ones, each company once. A server match stays listed even where the local matcher would miss it, and the chosen company stays listed after its search clears. A pending search shows the skeleton, not "No companies match", and a failed one offers Retry. Quick Access matches take every typed word in any order, on name or domain, through the matcher associated-record lists already used (`matchesEveryWord`). The pipeline dialog keeps a company picked from the server's matches so its validation and submit accept it.

## How it was found

A dev walk reported that "d4 Delta" found nothing in New contact. That literal case did not reproduce on dev, where contiguous words matched. Probing it showed the chooser's reach: a visible company ranked about 1,200th by recency answered "No companies match" while the server search found it. Reversed words failed in every company search.

## Prevention

`company-select.test.tsx` covers any-order matching, server matches appended after and deduped against the Quick Access ones, the keyboard row kept while they arrive, a server-only pick that stays listed, loading, and Retry. `create-contact.test.tsx` and a case in `add-pipeline-record.test.tsx` create a contact at a company only the server found. `virtual-list-layout.ts` lets jsdom tests render virtua rows without mocking the module. Each test fails without the fix.

## Prior art

- [#12221](https://github.com/macro-inc/macro/pull/12221): the merge dialog took its candidates from the bounded Quick Access list and missed older companies; it added the server search this fix reuses.
- [#902](https://github.com/macro-inc/macro-internal/pull/902): a picker inside a menu dropped spaces typed after letters; checked here, the chooser's combobox keeps them.
- [#12092](https://github.com/macro-inc/macro/pull/12092): rendering every picker row froze the list; the server's rows join the chooser's virtualized list.
