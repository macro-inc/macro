---
pr: 8218
title: "fix(crm): show split close beside the collapsed CRM sidebar toggle"
date: 2026-10-18
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/views/crm-workspace.test.tsx"
  - "apps/web/src/features/crm/views/crm-workspace.tsx"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: backfilled
---

# fix(crm): show split close beside the collapsed CRM sidebar toggle

[#8218](https://github.com/macro-inc/macro/pull/8218), merged 2026-10-18.

## Symptom

_not recorded_

## Root cause

Feedback: in split view, pipelines have no close (X) button. Close only lived in the CRM sidebar header, so once the sidebar was collapsed (or at narrow widths, where it moves into a menu) a pipeline or companies split could not be closed. Other split views put Close before their navigation toggle via the shared `ViewNavigationControls`, but CRM renders its own toggle.

Before: the CRM split (left) has no Close; Home (right) does.

[Before](https://cursor.com/agents/bc-2203f98f-a979-551d-be64-a6d9b164dce7/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fcrm-pipeline-split-close-before.png)

After: Close sits before the expand toggle, as in Home.

[After](https://cursor.com/agents/bc-2203f98f-a979-551d-be64-a6d9b164dce7/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fcrm-pipeline-split-close-after.png)

## Fix

- `crm-workspace.tsx`: CRM's `NavigationToggle` wraps its toggle in `SplitPanel.ControlGroup` with `SplitPanel.CloseButton` first, matching `ViewNavigationControls`. It covers the wide expand button and the narrow `Show CRM navigation` menu, and stays hidden when the split cannot close (single split).
- Unit test in `crm-workspace.test.tsx`: on a pipeline with the sidebar collapsed, Close renders right before `Expand CRM sidebar`. It fails without the fix.
- Agent guide: `crm.md` notes where Close sits while the sidebar is collapsed.

Checked on a local stack: Close closes only the CRM split and leaves Home open, and no Close shows when Companies is the only split.

<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-2203f98f-a979-551d-be64-a6d9b164dce7?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-2203f98f-a979-551d-be64-a6d9b164dce7&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/views/crm-workspace.test.tsx`

## Prior art

_not recorded_
