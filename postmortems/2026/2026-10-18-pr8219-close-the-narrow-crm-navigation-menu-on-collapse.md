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
source: enriched
---

# fix(crm): close the narrow CRM navigation menu on collapse

[#8219](https://github.com/macro-inc/macro/pull/8219), merged 2026-10-18.

## Symptom

Collapse CRM sidebar did nothing visible when the CRM navigation menu was open in a narrow split. It also changed the saved wide sidebar preference.

## Root cause

`CrmWorkspaceView` used the same preference-writing collapse callback for the docked sidebar and the narrow overlay.

## Fix

Pass the menu's close callback from `NavigationToggle` to the sidebar rendered in the overlay. The docked instance retains its saved preference callback.

## How it was found

User feedback described the issue, and it reproduced locally with CRM beside another split.

## Prevention

Added a narrow-collapse case in `crm-workspace.test.tsx`.

## Prior art

- [#8218](https://github.com/macro-inc/macro/pull/8218): Changed the collapsed CRM navigation controls, after which the narrow issue still reproduced.
