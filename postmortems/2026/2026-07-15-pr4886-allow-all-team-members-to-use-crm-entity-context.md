---
pr: 4886
title: "fix(crm): allow all team members to use CRM entity context menu actions"
date: 2026-07-15
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/actions/make-hide-company-action.ts"
  - "apps/web/src/features/next-soup/actions/make-set-company-property-action.ts"
  - "apps/web/src/features/next-soup/actions/use-entity-action-hotkeys.ts"
  - "apps/web/src/features/next-soup/soup-view/create-soup-entity-actions.ts"
severity: user-facing
source: backfilled
---

# fix(crm): allow all team members to use CRM entity context menu actions

[#4886](https://github.com/macro-inc/macro/pull/4886), merged 2026-07-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The right-click CRM actions on company rows — **Set stage / Set owner / Set revenue** and **Hide / Unhide company** — were gated to team admins/owners on the frontend, so regular members stopped seeing them entirely. These actions should be available to everyone on the team.

The gate was frontend-only: the backend enforces entity-level `EditAccessLevel` on `PUT /crm/companies/{id}/hidden` and on property saves, which regular team members already satisfy.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
