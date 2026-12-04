---
pr: 10337
title: "fix(properties): expose loaded entity picker pages"
date: 2026-11-12
area: "properties"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/crm/browser-test/archive/contact-edit.browser.e2e.ts"
  - "apps/web/src/features/crm/browser-test/archive/entity-preview.tsx"
  - "apps/web/src/features/crm/browser-test/archive/fixture.tsx"
  - "apps/web/src/features/crm/browser-test/archive/picker-preview.tsx"
  - "apps/web/src/features/crm/browser-test/archive/selector-pagination.browser.e2e.ts"
  - "apps/web/src/features/property/editors/selectors/PropertyEntitySelector.tsx"
  - "apps/web/src/lib/core/internal/browser-test/property-user-adapters.tsx"
  - "docs/agent-guide/crm.md"
  - "docs/agent-guide/navigation.md"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: backfilled
---

# fix(properties): expose loaded entity picker pages

[#10337](https://github.com/macro-inc/macro/pull/10337), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

The shared entity picker could load another page without changing the visible options. Query-backed results were capped again locally, and thread/generic pagination did not advance the email sources that supply their rows.

## Fix

- Render every loaded query-backed entity page while keeping explicit user rosters bounded.
- Advance Quick Access, browsed-email, and server-search sources as applicable, with shared loading, error, and end-of-results state.
- Cover company, contact, task, mixed-entity, thread, and generic pickers on desktop and touch with synthetic data.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/browser-test/archive/contact-edit.browser.e2e.ts`
- `apps/web/src/features/crm/browser-test/archive/entity-preview.tsx`
- `apps/web/src/features/crm/browser-test/archive/fixture.tsx`
- `apps/web/src/features/crm/browser-test/archive/picker-preview.tsx`
- `apps/web/src/features/crm/browser-test/archive/selector-pagination.browser.e2e.ts`
- `apps/web/src/lib/core/internal/browser-test/property-user-adapters.tsx`

## Prior art

_not recorded_
