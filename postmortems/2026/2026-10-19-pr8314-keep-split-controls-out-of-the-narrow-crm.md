---
pr: 8314
title: "fix(crm): keep split controls out of the narrow CRM navigation menu"
date: 2026-10-19
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/components/crm-sidebar.test.tsx"
  - "apps/web/src/features/crm/components/crm-sidebar.tsx"
  - "apps/web/src/features/crm/views/crm-workspace.test.tsx"
  - "apps/web/src/features/crm/views/crm-workspace.tsx"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: enriched
---

# fix(crm): keep split controls out of the narrow CRM navigation menu

[#8314](https://github.com/macro-inc/macro/pull/8314), merged 2026-10-19.

## Symptom

At narrow widths, the CRM navigation menu contained split Close and Collapse buttons. Collapse only dismissed the menu.

## Root cause

`CrmSidebar` rendered docked split controls even when mounted inside the narrow menu.

## Fix

Make the sidebar collapse action optional in `crm-sidebar.tsx` and omit both split controls from the narrow menu. Render split Close in the workspace header beside the menu trigger.

## How it was found

_not recorded_

## Prevention

`crm-sidebar.test.tsx` and `crm-workspace.test.tsx` cover the docked controls and narrow header placement.

## Prior art

- [#8218](https://github.com/macro-inc/macro/pull/8218): placed split Close beside the collapsed CRM sidebar toggle.
