---
pr: 4205
title: "fix(crm): wipe cached company emails on hide/email-sync toggle"
date: 2026-06-18
area: "crm"
crates: []
paths:
  - "js/app/packages/queries/crm/companies.ts"
severity: user-facing
source: enriched
---

# fix(crm): wipe cached company emails on hide/email-sync toggle

[#4205](https://github.com/macro-inc/macro/pull/4205), merged 2026-06-18.

## Symptom

Hiding a CRM company or changing its email sync setting left old email threads visible until a full refresh.

## Root cause

The company mutations only invalidated the Soup queries. Invalidated rows remained cached, and navigating away on hide left the email query inactive.

## Fix

`queries/crm/companies.ts` adds eviction of matching company-email queries to both mutations. The predicate matches the company's domains against the Team and Me email query filters.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
