---
pr: 13445
title: "fix(crm): open a record's references from every tab"
date: 2026-12-03
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/crm-route.test.ts"
  - "apps/web/src/features/crm/crm-route.ts"
  - "apps/web/src/features/crm/route-adapter.test.tsx"
  - "apps/web/src/features/crm/route-adapter.ts"
  - "docs/agent-guide/crm.md"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(crm): open a record's references from every tab

[#13445](https://github.com/macro-inc/macro/pull/13445), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

A company's or person's details panel lists **References**: the tasks, notes, emails and calls that name the record. A reference opened through the route of the tab the record was showing. On a tab with no item route of its own (Team, Projects) the split router couldn't resolve the target, so the click did nothing. On Tasks, Emails and Calls the route takes the item's type from the tab, so a reference of another type opened as the wrong thing: a task clicked on Emails opened as an email thread and showed a 404.

## Fix

`crmSectionListsItem` (`features/crm/crm-route.ts`) says whether a tab lists an item's type. `itemDestination` uses the tab's own route only then. Everything else goes to the record item route that Files and Overview items already use: `/<record>/<id>/<tab>/<item-type>/<item-id>[/<file-type>[/<sub-type>]]`, for example `/company/<id>/team/document/<id>/md/task`. Its params now accept every record tab, and a refinement rejects the combinations that repeat a tab's own type (`/emails/email/<id>`, `/tasks/document/<id>/md/task`), which stay unresolvable as before.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/crm-route.test.ts`
- `apps/web/src/features/crm/route-adapter.test.tsx`

## Prior art

_not recorded_
