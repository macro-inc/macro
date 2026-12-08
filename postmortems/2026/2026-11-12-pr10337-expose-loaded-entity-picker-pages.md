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
source: enriched
---

# fix(properties): expose loaded entity picker pages

[#10337](https://github.com/macro-inc/macro/pull/10337), merged 2026-11-12.

## Symptom

Loading another entity picker page could leave the visible options unchanged.

## Root cause

`PropertyEntitySelector` capped loaded query results locally, and pagination did not advance all relevant email sources.

## Fix

`PropertyEntitySelector.tsx` renders all loaded query-backed pages and advances the applicable quick-access, browsed email, and search streams. It shares loading, error, and end-of-results state.

## How it was found

_not recorded_

## Prevention

`crm/browser-test/archive/selector-pagination.browser.e2e.ts` covers pagination across picker types and layouts.

## Prior art

None found.
