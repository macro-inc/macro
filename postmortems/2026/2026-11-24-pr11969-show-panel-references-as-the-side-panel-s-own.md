---
pr: 11969
title: "fix(crm): show panel References as the side panel's own item rows"
date: 2026-11-24
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/browser-test/archive/archive.browser.e2e.ts"
  - "apps/web/src/features/crm/browser-test/archive/entity-preview.tsx"
  - "apps/web/src/features/crm/browser-test/archive/preview-adapters.ts"
  - "apps/web/src/features/crm/components/list-state.tsx"
  - "apps/web/src/features/crm/views/record-associations.tsx"
  - "apps/web/src/features/crm/views/record-item-list.test.tsx"
  - "apps/web/src/features/crm/views/record-item-list.tsx"
  - "docs/design/crm-references-scope.md"
severity: user-facing
source: backfilled
---

# fix(crm): show panel References as the side panel's own item rows

[#11969](https://github.com/macro-inc/macro/pull/11969), merged 2026-11-24.

## Symptom

_not recorded_

## Root cause

In the contact and company information panels, References listed its items with the unified list's rows, while everything else in the panel follows the side panel's scale. Measured on dev:

- References titles were 14px; the section titles and the Properties and Record details rows are 12px.
- Rows were 40px tall; Properties rows are 28px with 4px gaps.
- Titles started 52px past the section's text edge.
- On touch devices the list's bold mobile rows showed instead.

A document's or task's References section lists its items as compact 12px rows at the text edge, so the CRM panel looked like a different surface.

## Fix

`RecordItemList` takes `panel` in place of `narrowLayout`, which only the References section passed. In the panel it renders `PanelItemRow` instead of `ListEntity`:

- **Shape:** the shape of a document's References row (`ReferenceRow` in `lib/core/component/References.tsx`). The item's icon (`EntityRowIcon`) and title (`EntityRowTitle`) sit in a 32px row (`py-1`, 12px text) that starts at the section's text edge, with the same hover and focus ring.
- **Opening:** it uses the list rows' path, the CRM workspace's `openItem` with the click or key event, falling back to `openEntity`. Split reuse and modified clicks behave as before. Enter and Space open it from the keyboard.

The shared condensed layout in `ListEntity` and the other CRM lists (Emails, Files, Calls, Team) are unchanged.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/browser-test/archive/archive.browser.e2e.ts`
- `apps/web/src/features/crm/browser-test/archive/entity-preview.tsx`
- `apps/web/src/features/crm/browser-test/archive/preview-adapters.ts`
- `apps/web/src/features/crm/views/record-item-list.test.tsx`

## Prior art

_not recorded_
