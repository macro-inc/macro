---
pr: 12667
title: "fix(crm): keep list sort from sidebar, sort on Enter, mark sorted column"
date: 2026-12-01
area: "crm"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/primitives/apply-view.test.ts"
  - "apps/web/src/features/crm/primitives/apply-view.ts"
  - "apps/web/src/features/crm/views/crm-workspace.test.tsx"
  - "apps/web/src/features/crm/views/crm-workspace.tsx"
  - "apps/web/src/features/crm/views/list-sort-header.test.tsx"
  - "apps/web/src/features/crm/views/list-sort-header.tsx"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: enriched
---

# fix(crm): keep list sort from sidebar, sort on Enter, mark sorted column

[#12667](https://github.com/macro-inc/macro/pull/12667), merged 2026-12-01.

## Symptom

Switching between Companies and People could reset the selected CRM sort. Enter on a sort header opened a row, and both headers showed similar arrows.

## Root cause

Applying a sidebar view without a sort reset it to Last interaction. The list's Enter handler took priority over the focused header button.

## Fix

Pass `keepSort` through `createApplyCrmView` for the sidebar selections. Mark sort headers as owning Enter and show the direction arrow on the active sort column.

## How it was found

_not recorded_

## Prevention

`apply-view.test.ts`, `crm-workspace.test.tsx`, and `list-sort-header.test.tsx` cover sort persistence and header interaction.

## Prior art

- [#12535](https://github.com/macro-inc/macro/pull/12535): added the Companies and People sort controls.
