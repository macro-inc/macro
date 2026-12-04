---
pr: 8077
title: "fix(crm): sync Customers tab state with URL search and history"
date: 2026-10-15
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/context/workspace-context.tsx"
  - "apps/web/src/features/crm/crm-route.test.ts"
  - "apps/web/src/features/crm/crm-route.ts"
  - "apps/web/src/features/crm/crm.tsx"
  - "apps/web/src/features/crm/route-views.tsx"
  - "apps/web/src/features/crm/views/crm-workspace.test.tsx"
  - "apps/web/src/features/crm/views/crm-workspace.tsx"
  - "apps/web/src/features/crm/views/default-view.tsx"
  - "apps/web/src/features/crm/workspace-adapter.tsx"
  - "docs/AGENT_GUIDE/navigation.md"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: backfilled
---

# fix(crm): sync Customers tab state with URL search and history

[#8077](https://github.com/macro-inc/macro/pull/8077), merged 2026-10-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Sync the Customers (`Companies`, `People`, `Pipelines`, `Lists`, and `Hidden`) active tab with the pane URL search parameter `sN.crm.tab` so browser Back and Forward restore the selected CRM tab.

- Add `tab` (default `'active'`) to `crmSearch` in `apps/web/src/features/crm/crm-route.ts` and serialize `tab: pipelineTab(pipelineId)` in `crmPipelineSearch(pipelineId)`.
- Support `*.crm.tab=pipeline:<uuid>` in `crmViewReference(query)` alongside legacy `?crmView=`.
- Wire `createSearchParams(crmSearch)` into `CrmRouteSearch` in `CompaniesRouteView` (`apps/web/src/features/crm/route-views.tsx`) with `history: 'push'` on user tab changes and `history: 'replace'` when `CrmDefaultViewLoader` applies a saved default view on mount.
- Reconcile `routeSearch.tab` changes back into `soupView.setActiveTab` and preset filters on browser Back / Forward in `createCrmWorkspace` (`apps/web/src/features/crm/workspace-adapter.tsx`), and close any open inline record when `activeTab` changes (`apps/web/src/features/crm/views/crm-workspace.tsx`).
- Update `docs/AGENT_GUIDE/navigation.md` and `docs/AGENT_GUIDE/surfaces.md` to document `sN.crm.tab`.

## How it was found

_not recorded_

## Prevention

- `nix develop -c just check`
- `bunx vitest run src/features/crm/` (27 test files, 113 tests passed)
- Verified in headless Chrome against `http://localhost:3000/app/companies` across `Companies`, `People`, and `Sales Pipeline` with `page.goBack()` and `page.goForward()`:

[Companies tab (/app/companies)](https://cursor.com/agents/bc-463e79d8-ba77-4618-b5ee-cbf76997c787/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fcrm-tab-1-companies.png)
[People tab (/app/companies?s0.crm.tab=people)](https://cursor.com/agents/bc-463e79d8-ba77-4618-b5ee-cbf76997c787/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fcrm-tab-2-people.png)
[Sales Pipeline tab (/app/companies?s0.crm.tab=pipeline:...)](https://cursor.com/agents/bc-463e79d8-ba77-4618-b5ee-cbf76997c787/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fcrm-tab-3-pipeline.png)
[Browser Back to Sales Pipeline](https://cursor.com/agents/bc-463e79d8-ba77-4618-b5ee-cbf76997c787/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fcrm-tab-4-back-pipeline.png)
[Browser Back to People](https://cursor.com/agents/bc-463e79d8-ba77-4618-b5ee-cbf76997c787/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fcrm-tab-5-back-people.png)

<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-463e79d8-ba77-4618-b5ee-cbf76997c787?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-463e79d8-ba77-4618-b5ee-cbf76997c787&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
