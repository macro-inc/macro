---
pr: 9505
title: "fix(crm): add admin discovery for removed people"
date: 2026-11-04
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/browser-test/people/entity-preview.ts"
  - "apps/web/src/features/crm/browser-test/people/fixture.tsx"
  - "apps/web/src/features/crm/browser-test/people/graphql-preview.ts"
  - "apps/web/src/features/crm/browser-test/people/index.html"
  - "apps/web/src/features/crm/browser-test/people/people.browser.e2e.ts"
  - "apps/web/src/features/crm/browser-test/people/playwright.config.ts"
  - "apps/web/src/features/crm/browser-test/people/preview-adapters.ts"
  - "apps/web/src/features/crm/browser-test/people/vite.config.ts"
  - "apps/web/src/features/crm/collection-filters.ts"
  - "apps/web/src/features/crm/components/people-display-menu.tsx"
  - "apps/web/src/features/crm/context/workspace-context.tsx"
  - "apps/web/src/features/crm/primitives/people-visibility.test.ts"
  - "apps/web/src/features/crm/primitives/people-visibility.ts"
  - "apps/web/src/features/crm/queries/blocked-domains.ts"
  - "apps/web/src/features/crm/queries/contact-visibility.test.tsx"
  - "apps/web/src/features/crm/queries/contacts.ts"
  - "apps/web/src/features/crm/queries/list-refresh.ts"
  - "apps/web/src/features/crm/views/crm-workspace.test.tsx"
  - "apps/web/src/features/crm/views/crm-workspace.tsx"
  - "apps/web/src/features/crm/views/empty-state.tsx"
  - "apps/web/src/features/crm/workspace-adapter.tsx"
  - "apps/web/src/features/next-soup/filters/configs/base.ts"
  - "apps/web/src/features/next-soup/filters/configs/entity.ts"
  - "apps/web/src/features/next-soup/filters/configs/index.ts"
  - "apps/web/src/features/next-soup/filters/filter-store/compile.ts"
  - "apps/web/src/features/next-soup/filters/filter-store/types.ts"
  - "apps/web/src/lib/i18n/locales/en/view-menus.ts"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: backfilled
---

# fix(crm): add admin discovery for removed people

[#9505](https://github.com/macro-inc/macro/pull/9505), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

Removed contacts disappeared from normal People lists without a way for team admins and owners to find them for restoration.

## Fix

- Add an admin/owner-only **Show removed people** display option scoped to the current CRM team, with server-backed search and pagination.
- Reset removed mode when the account, team, role or active list changes, and reject stale or injected hidden rows outside that scope.
- Refresh mounted contact lists after remove/restore, retaining unfiled contacts and hidden-parent behavior.
- Document discovery and restoration alongside the existing eye action.

[Desktop and phone component proof](https://gab-dev.tail90e751.ts.net/crm-removed-people/). These screenshots show repository components in an isolated synthetic host, not an authenticated app session; routing, rows, session and network responses are fixtures.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/browser-test/people/entity-preview.ts`
- `apps/web/src/features/crm/browser-test/people/fixture.tsx`
- `apps/web/src/features/crm/browser-test/people/graphql-preview.ts`
- `apps/web/src/features/crm/browser-test/people/index.html`
- `apps/web/src/features/crm/browser-test/people/people.browser.e2e.ts`
- `apps/web/src/features/crm/browser-test/people/playwright.config.ts`
- `apps/web/src/features/crm/browser-test/people/preview-adapters.ts`
- `apps/web/src/features/crm/browser-test/people/vite.config.ts`
- `apps/web/src/features/crm/primitives/people-visibility.test.ts`
- `apps/web/src/features/crm/queries/contact-visibility.test.tsx`
- `apps/web/src/features/crm/views/crm-workspace.test.tsx`

## Prior art

_not recorded_
