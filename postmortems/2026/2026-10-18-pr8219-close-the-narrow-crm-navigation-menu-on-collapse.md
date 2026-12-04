---
pr: 8219
title: "fix(crm): close the narrow CRM navigation menu on collapse"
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

# fix(crm): close the narrow CRM navigation menu on collapse

[#8219](https://github.com/macro-inc/macro/pull/8219), merged 2026-10-18.

## Symptom

_not recorded_

## Root cause

Feedback: in split view, the collapse-sidebar button does nothing when a pipeline is open. A split under 720px wide switches CRM to its narrow layout, where the sidebar opens from the `Show CRM navigation` menu. The `Collapse CRM sidebar` button in that menu only wrote the wide-layout preference, so the menu stayed open and nothing visibly changed. It also flipped the saved wide preference, which the shared navigation rule says a narrow overlay must never do. This still reproduces on main after #8218.

Before: after clicking Collapse (red ring), the menu is still open.

[Before](https://cursor.com/agents/bc-2203f98f-a979-551d-be64-a6d9b164dce7/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fcrm-narrow-collapse-before.png)

After: the same click closes the menu.

[After](https://cursor.com/agents/bc-2203f98f-a979-551d-be64-a6d9b164dce7/artifacts?path=%2Fopt%2Fcursor%2Fartifacts%2Fcrm-narrow-collapse-after.png)

## Fix

- `crm-workspace.tsx`: `NavigationToggle` passes its menu close to its children, and `sidebar()` takes an optional collapse handler. In the menu, Collapse closes it; the docked sidebar still saves the preference as before.
- Unit test in `crm-workspace.test.tsx`: in the narrow layout, Collapse closes the menu and does not save the preference. It fails without the fix.
- Agent guide: `crm.md` notes the narrow behavior.

Checked on a local stack at 1100px with Companies beside Home, on current main merged in: the menu closes and `macro:pref:crm:sidebar-collapsed` stays unset. At 1600px the docked Collapse still collapses and persists.

<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-2203f98f-a979-551d-be64-a6d9b164dce7?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-2203f98f-a979-551d-be64-a6d9b164dce7&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/views/crm-workspace.test.tsx`

## Prior art

_not recorded_
