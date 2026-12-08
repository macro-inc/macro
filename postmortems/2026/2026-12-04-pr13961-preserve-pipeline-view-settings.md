---
pr: 13961
title: "fix(crm): preserve pipeline view settings across visits"
date: 2026-12-04
area: "crm"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/crm/pipeline-adapter.tsx"
  - "apps/web/src/features/crm/pipeline-view-state.ts"
  - "apps/web/tests/functional/pipeline-view-settings/fixture.tsx"
  - "apps/web/tests/functional/pipeline-view-settings.spec.ts"
severity: user-facing
source: written
---

# fix(crm): preserve pipeline view settings across visits

## Symptom

A sort selected on a pipeline's All records view disappeared after leaving and
reopening the pipeline or reloading the page.

## Root cause

The selected named view ID used persistent browser preferences, but All records
kept its query and layout only in a component signal. Unmounting discarded them.
Named views already stored sort, filters and layout through pipeline operations.

## Fix

Keep All records settings in the existing browser preference storage, scoped by
pipeline, dropping references to deleted columns on restoration. Refresh the
view-settings schema after grid columns are added or deleted, so new columns
are not mistaken for deleted ones. Preserve named views' shared storage and the existing defaults.

## How it was found

Browser reproduction on a private throwaway pipeline and tracing the view state
and saved-view operations confirmed the split between temporary and saved state.

## Prevention

Browser regressions use the production view state and sort controls to check
leaving and reopening, isolation between pipelines, and column-header sort after
a reload, including a layout change while the schema is still loading. A cache
regression verifies that adding or deleting columns refreshes the schema used
by view settings, while ordinary row writes do not.

## Prior art

- [#8852](https://github.com/macro-inc/macro/pull/8852): Saved board positions need a restoration path scoped to the selected view.
- [#12667](https://github.com/macro-inc/macro/pull/12667): Sidebar navigation must preserve a chosen sort when applying another view.
