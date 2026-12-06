---
pr: 8087
title: "fix(crm): unify associated record list styling"
date: 2026-10-15
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/components/view-shell/SearchBar.tsx"
  - "apps/web/src/features/crm/components/record-section.tsx"
  - "apps/web/src/features/crm/context/crm-context.tsx"
  - "apps/web/src/features/crm/core/record-search.ts"
  - "apps/web/src/features/crm/crm-adapter.ts"
  - "apps/web/src/features/crm/record-tasks-adapter.tsx"
  - "apps/web/src/features/crm/views/company-contacts-section.test.tsx"
  - "apps/web/src/features/crm/views/company-contacts-section.tsx"
  - "apps/web/src/features/crm/views/company-detail.tsx"
  - "apps/web/src/features/crm/views/company-emails-section.tsx"
  - "apps/web/src/features/crm/views/contact-emails-section.tsx"
  - "apps/web/src/features/crm/views/record-associations.tsx"
  - "apps/web/src/features/crm/views/record-item-list.test.tsx"
  - "apps/web/src/features/crm/views/record-item-list.tsx"
  - "apps/web/src/features/crm/views/record-row.tsx"
  - "apps/web/src/features/entity/composed/ListEntity.tsx"
  - "apps/web/src/features/entity/composed/list-entity/call.tsx"
  - "apps/web/src/features/entity/composed/list-entity/narrow-condensed-layout.tsx"
  - "apps/web/src/features/entity/composed/list-entity/narrow-layout.tsx"
  - "apps/web/src/features/entity/composed/list-entity/narrow-single-line-layout.tsx"
  - "apps/web/src/features/entity/composed/list-entity/shared.tsx"
  - "apps/web/src/features/entity/composed/list-entity/wide-layout.tsx"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: enriched
---

# fix(crm): unify associated record list styling

[#8087](https://github.com/macro-inc/macro/pull/8087), merged 2026-10-15.

## Symptom

Company and contact associated tabs showed inconsistent controls, spacing, and create buttons.

## Root cause

The associated views defined separate toolbars and row layouts.

## Fix

`record-section.tsx` provides shared toolbar structure with a compact `SearchBar`. The associated views use compact Soup rows and align their creation buttons with the project task view.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/crm/views/company-contacts-section.test.tsx` and `record-item-list.test.tsx` cover associated lists.

## Prior art

None found.
