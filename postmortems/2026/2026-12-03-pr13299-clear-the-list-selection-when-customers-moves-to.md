---
pr: 13299
title: "fix(crm): clear the list selection when Customers moves to another list"
date: 2026-12-03
area: "crm"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/crm.mdx"
  - "apps/web/src/features/crm/browser-test/member-access/fixture.tsx"
  - "apps/web/src/features/crm/browser-test/member-access/member-access.browser.e2e.ts"
  - "apps/web/src/features/crm/browser-test/member-access/workspace-adapters.tsx"
  - "apps/web/src/features/crm/views/crm-workspace.tsx"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: enriched
---

# fix(crm): clear the list selection when Customers moves to another list

[#13299](https://github.com/macro-inc/macro/pull/13299), merged 2026-12-03.

## Symptom

Companies selected in Customers stayed selected after switching to People, leaving the Companies toolbar over the People list.

## Root cause

In `features/crm/views/crm-workspace.tsx`, the tabs shared one selection and navigation did not clear it.

## Fix

Clear the selection when the active Customers tab changes. Preserve selection when reselecting the current tab.

## How it was found

_not recorded_

## Prevention

Add desktop and phone selection coverage in `features/crm/browser-test/member-access/member-access.browser.e2e.ts`.

## Prior art

None found.
