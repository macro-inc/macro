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
source: backfilled
---

# fix(crm): unify associated record list styling

[#8087](https://github.com/macro-inc/macro/pull/8087), merged 2026-10-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Company and contact associated tabs had inconsistent toolbars, list spacing, and creation buttons. Use a shared compact toolbar and Soup row layout so the tabs line up with one another and with the project task view.

## How it was found

_not recorded_

## Prevention

- 139 tests passed across CRM and Soup list components.
- `bun run type-check` passed.
- `CHECK_BASE=HEAD just check` passed.
- Browser-checked company/contact tabs, button sizing, search-field heights, and live CRM data.

The temporary sample-data fixtures and preview controls are excluded from this PR. No backend data or migrations are changed.

## Prior art

_not recorded_
