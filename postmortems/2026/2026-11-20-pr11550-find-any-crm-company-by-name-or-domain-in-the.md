---
pr: 11550
title: "fix(property): find any CRM company by name or domain in the Companies picker"
date: 2026-11-20
area: "property"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/crm-search.ts"
  - "apps/web/src/features/crm/queries/company-search.test.ts"
  - "apps/web/src/features/crm/queries/company-search.ts"
  - "apps/web/src/features/property/editors/popover/EntityEditor.test.tsx"
  - "apps/web/src/features/property/editors/selectors/PropertyEntitySelector.test.tsx"
  - "apps/web/src/features/property/editors/selectors/PropertyEntitySelector.tsx"
  - "apps/web/src/features/property/editors/selectors/entityUtils.ts"
severity: user-facing
source: backfilled
---

# fix(property): find any CRM company by name or domain in the Companies picker

[#11550](https://github.com/macro-inc/macro/pull/11550), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

A task's Companies property picker (side panel, Companies > Add) answered "No companies found" for companies that Customers lists. Like the Contacts picker before #11525, it read only Quick Access: the 500 most recently viewed or updated companies plus whatever the local cache has backfilled. On dev, a team with about 2.9k visible companies showed the empty state for a company that was the ~2,300th most recently updated. It also missed recent companies typed by domain: Quick Access matched them by domain, and the picker's own ranking then dropped them because it compared the text with the company name only.

## Fix

A typed search in a picker that allows companies also reads the search service's company name and domain match (`search_company_names`), the source of Cmd+K's company results. Its rows follow the local rows, as the picker already does for email threads.

```
typed text ──┬─ Quick Access (recent + cached companies), ranked locally ─┐
             └─ 250 ms ─ unified /search, CRM companies only ─────────────┴─ local rows, then server rows not already listed
empty text ──── Quick Access recents only (unchanged)
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/queries/company-search.test.ts`
- `apps/web/src/features/property/editors/popover/EntityEditor.test.tsx`
- `apps/web/src/features/property/editors/selectors/PropertyEntitySelector.test.tsx`

## Prior art

_not recorded_
