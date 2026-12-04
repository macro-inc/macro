---
pr: 11578
title: "fix(settings): show CRM access inline in each member row"
date: 2026-11-20
area: "settings"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/settings/TeamMembers.tsx"
  - "apps/web/src/features/settings/browser-test/team-agents/team-agents.browser.e2e.ts"
  - "apps/web/src/lib/i18n/locales/en/crm.ts"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: enriched
---

# fix(settings): show CRM access inline in each member row

[#11578](https://github.com/macro-inc/macro/pull/11578), merged 2026-11-20.

## Symptom

The Team Members CRM control stretched every row and repeated the same access note beneath owner and admin rows.

## Root cause

`TeamMembers.tsx` rendered a dedicated full-width access block beneath the existing controls.

## Fix

The member row includes a compact, accessibly named CRM switch before Remove. A single note below the list explains access for owners and admins.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/settings/browser-test/team-agents/team-agents.browser.e2e.ts` covers the team controls.

## Prior art

None found.
