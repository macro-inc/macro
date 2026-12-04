---
pr: 7839
title: "fix(crm): remove the mobile tab vignette and hide Stage by default"
date: 2026-10-09
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/componentRegistry.tsx"
  - "apps/web/src/features/crm/core/display-options.ts"
  - "apps/web/src/features/crm/views/crm-workspace.tsx"
  - "apps/web/src/features/crm/views/saved-views-menu.tsx"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: backfilled
---

# fix(crm): remove the mobile tab vignette and hide Stage by default

[#7839](https://github.com/macro-inc/macro/pull/7839), merged 2026-10-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fixes three issues in the CRM view.

- **Vignette over the mobile tabs (iOS).** On touch devices, Companies still used the legacy split layout, so iOS drew the floating split header and its top fade over the tab strip that #7800 moved into the view's own header. Companies now uses the composable layout on touch, like Documents and Tasks. The list under the tabs also drops the top inset that was reserved for the floating header (the same approach as Agents), so no gap appears.
- **Bordered Display options button on desktop.** It is now a ghost button, matching the group, filter and views buttons beside it.
- **Stage column on by default.** The Companies list now shows Owner and Revenue by default. Stage, Owner and Revenue can all still be toggled from Display options. The choice is saved per device, so anyone who has toggled a column before keeps their saved set.

## How it was found

_not recorded_

## Prevention

- Type-check, biome and `just check` pass.
- 202 unit tests pass (CRM, split layout, mobile).
- Not checked visually. The fade only renders in the iOS app, so the mobile fix needs confirming on a device after deploy.

## Prior art

_not recorded_
