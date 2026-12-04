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
source: backfilled
---

# fix(crm): find older companies and only this team's records in the merge pickers

[#12221](https://github.com/macro-inc/macro/pull/12221), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The merge dialog's company picker listed only the companies Quick Access keeps (the 500 most recently updated), so an older duplicate couldn't be found with Merge with…. While a search is typed, it now adds the search service's matches through a new `CrmContext.createCompanySearch`, as the people picker does with its server search. Both pickers also listed the viewer's other teams' companies and people, which a merge refuses as if they were missing; they now list only the current team's records (`createTeamSource`), and the agent guide says so. While typing settles or the team loads, the pickers read as loading rather than "no matches" or the previous search's rows, and a failed search or team read offers Retry.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/browser-test/stage-requirements.tsx`
- `apps/web/src/features/crm/crm-search.test.ts`
- `apps/web/src/features/crm/views/merge-dialog.test.tsx`

## Prior art

_not recorded_
