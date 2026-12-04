---
pr: 8223
title: "fix(crm): open a shared pipeline link while Customers is open"
date: 2026-10-18
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/crm-route.ts"
  - "apps/web/src/features/crm/route-views.test.tsx"
  - "apps/web/src/features/crm/route-views.tsx"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: backfilled
---

# fix(crm): open a shared pipeline link while Customers is open

[#8223](https://github.com/macro-inc/macro/pull/8223), merged 2026-10-18.

## Symptom

_not recorded_

## Root cause

Feedback: 'Copy link' on a pipeline makes a crmView URL that doesn't open the pipeline. On a full page load the link already works (#8077 made the initial tab honor `crmView`). It fails when the link is followed inside the app while the split already shows Customers. The split stays mounted, and `CompaniesRouteView` only read `crmView` once, on mount, so you land on the Companies list. The router doesn't run middleware for this either: from the default Companies tab, the pane location is unchanged, so the pane isn't a navigation target.

Before: following the copied link (yellow) from the Companies list stays on Companies.

[Before](https://cursor.com/agents/bc-2203f98f-a979-551d-be64-a6d9b164dce7/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fcrm-pipeline-link-before.png)

After: the same click opens the pipeline.

[After](https://cursor.com/agents/bc-2203f98f-a979-551d-be64-a6d9b164dce7/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fcrm-pipeline-link-after.png)

## Fix

- `route-views.tsx`: Customers watches the `crmView` pipeline in the URL, using `useLocation` behind a memo. When a new one arrives, it writes the existing pipeline request (`tab`, `pipeline`, fresh `seek`), which the mounted workspace already follows. Links to non-pipeline views are left alone, and moving between Customers tabs doesn't re-trigger it, even though the link stays in the URL.
- `crm-route.ts`: `crmViewPipelineId` reads that pipeline from a query.
- New `route-views.test.tsx`: a pipeline link arriving while Customers is open requests the pipeline exactly once, and links to other views do nothing. It fails without the fix.
- Agent guide: `crm.md` notes the link works inside an open Customers split.

Checked on a local stack by clicking the copied link from three starting points: Companies on its default tab, Companies on People, and Home. All three open the pipeline. After landing, People, Back, Forward and Companies all behave normally.

Known gap: if you follow the link, move to another Customers tab in that same split, then follow the identical link again, the pipeline doesn't re-open, because that `crmView` never left the URL. A full page load or a different pipeline link still works.

<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-2203f98f-a979-551d-be64-a6d9b164dce7?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-2203f98f-a979-551d-be64-a6d9b164dce7&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/route-views.test.tsx`

## Prior art

_not recorded_
