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
source: enriched
---

# fix(crm): add admin discovery for removed people

[#9505](https://github.com/macro-inc/macro/pull/9505), merged 2026-11-04.

## Symptom

Team admins and owners could remove a CRM person from normal lists but had no list view for finding that person again.

## Root cause

The People list only requested active contacts, and visibility mutations did not refresh mounted GraphQL reader membership.

## Fix

`people-display-menu.tsx` adds a team-scoped Show removed people mode for admins and owners. `collection-filters.ts` defines the hidden filter for server search and pagination, and contact visibility mutations refresh mounted lists.

## How it was found

_not recorded_

## Prevention

`people-visibility.test.ts`, `contact-visibility.test.tsx`, and the People browser tests cover visibility scope, refresh, and restoration.

## Prior art

- [#9502](https://github.com/macro-inc/macro/pull/9502): Earlier work on contact visibility actions and team-list refreshes.
