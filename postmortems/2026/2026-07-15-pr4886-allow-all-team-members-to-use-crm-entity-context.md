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
source: enriched
---

# fix(crm): allow all team members to use CRM entity context menu actions

[#4886](https://github.com/macro-inc/macro/pull/4886), merged 2026-07-15.

## Symptom

Regular team members could not see the CRM stage, owner, revenue, or Hide and Unhide actions in the company row context menu.

## Root cause

The frontend `canExecute` predicates required `isTeamAdmin()` even when the user met the backend's entity edit requirement.

## Fix

The company action predicates now check the CRM entity type. The action factories and Soup wiring drop the admin callback, with the mutation still subject to backend entity authorization.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
