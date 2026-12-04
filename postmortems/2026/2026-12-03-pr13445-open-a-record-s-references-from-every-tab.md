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
source: enriched
---

# fix(crm): open a record's references from every tab

[#13445](https://github.com/macro-inc/macro/pull/13445), merged 2026-12-03.

## Symptom

In a company or contact record, clicking a reference from a tab that did not list its type could do nothing or open an item of the wrong type.

## Root cause

CRM routes inferred the referenced item's type from the active tab. Some tabs had no item route and others forced their native item type.

## Fix

The CRM route and adapter preserve explicit item type and document metadata for references opened from a different tab. The originating tab stays in the route so closing or using Back restores it.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/crm/crm-route.test.ts` and `route-adapter.test.tsx` cover typed references and navigation across tabs.

## Prior art

- [#13417](https://github.com/macro-inc/macro/pull/13417): fixed opening email references from a CRM record's Overview.
