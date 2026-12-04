---
pr: 11525
title: "fix(property): find any CRM contact by name or email in the Contacts picker"
date: 2026-11-20
area: "property"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/queries/contact-suggestions.ts"
  - "apps/web/src/features/crm/record-adapter.ts"
  - "apps/web/src/features/property/editors/popover/EntityEditor.test.tsx"
  - "apps/web/src/features/property/editors/selectors/PropertyEntitySelector.test.tsx"
  - "apps/web/src/features/property/editors/selectors/PropertyEntitySelector.tsx"
severity: user-facing
source: enriched
---

# fix(property): find any CRM contact by name or email in the Contacts picker

[#11525](https://github.com/macro-inc/macro/pull/11525), merged 2026-11-20.

## Symptom

The task Contacts picker could say “No contacts found” for an older contact visible in Customers.

## Root cause

In `PropertyEntitySelector.tsx`, searches used only the bounded Quick Access list and locally backfilled contacts.

## Fix

Fetch debounced server contact results when the picker allows contacts and has a query. Merge them with Quick Access results, deduplicate by address, and preserve the existing ranking.

## How it was found

A development team with thousands of contacts reproduced the empty picker for an older listed contact.

## Prevention

Add picker and editor coverage in `PropertyEntitySelector.test.tsx` and `EntityEditor.test.tsx`.

## Prior art

None found.
