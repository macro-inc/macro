---
pr: 12221
title: "fix(crm): find older companies and only this team's records in the merge pickers"
date: 2026-11-25
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/crm/browser-test/stage-requirements.tsx"
  - "apps/web/src/features/crm/context/crm-context.tsx"
  - "apps/web/src/features/crm/crm-adapter.ts"
  - "apps/web/src/features/crm/crm-search.test.ts"
  - "apps/web/src/features/crm/crm-search.ts"
  - "apps/web/src/features/crm/record-adapter.ts"
  - "apps/web/src/features/crm/views/merge-dialog.test.tsx"
  - "apps/web/src/features/crm/views/merge-dialog.tsx"
  - "apps/web/src/lib/i18n/locales/en/crm.ts"
  - "docs/agent-guide/crm.md"
severity: user-facing
source: enriched
---

# fix(crm): find older companies and only this team's records in the merge pickers

[#12221](https://github.com/macro-inc/macro/pull/12221), merged 2026-11-25.

## Symptom

The CRM merge picker missed older companies and offered records from other teams that could not be merged.

## Root cause

Company candidates came only from the bounded Quick Access list, and candidate lists were not restricted to the active team.

## Fix

Add server company search through `CrmContext.createCompanySearch` and scope both pickers using `createTeamSource`. Expose loading and retry states for the search and team lookup.

## How it was found

_not recorded_

## Prevention

Add company search and team selection coverage in `features/crm/crm-search.test.ts` and `views/merge-dialog.test.tsx`.

## Prior art

None found.
