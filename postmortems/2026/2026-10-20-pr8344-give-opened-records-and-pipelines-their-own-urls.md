---
pr: 8344
title: "fix(crm): give opened records and pipelines their own URLs"
date: 2026-10-20
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/split-router/app-middleware.ts"
  - "apps/web/src/features/block-pipeline/component/PipelineBlock.tsx"
  - "apps/web/src/features/crm/README.md"
  - "apps/web/src/features/crm/context/crm-context.tsx"
  - "apps/web/src/features/crm/context/workspace-context.tsx"
  - "apps/web/src/features/crm/core/record.ts"
  - "apps/web/src/features/crm/crm-adapter.ts"
  - "apps/web/src/features/crm/crm-hosted-content.ts"
  - "apps/web/src/features/crm/crm-route.test.ts"
  - "apps/web/src/features/crm/crm-route.ts"
  - "apps/web/src/features/crm/crm.tsx"
  - "apps/web/src/features/crm/navigation-adapter.ts"
  - "apps/web/src/features/crm/route-adapter.test.tsx"
  - "apps/web/src/features/crm/route-adapter.ts"
  - "apps/web/src/features/crm/route-views.test.tsx"
  - "apps/web/src/features/crm/route-views.tsx"
  - "apps/web/src/features/crm/views/crm-workspace.test.tsx"
  - "apps/web/src/features/crm/views/crm-workspace.tsx"
  - "apps/web/src/features/crm/views/record-detail.test.tsx"
  - "apps/web/src/features/crm/views/record-detail.tsx"
  - "apps/web/src/features/crm/workspace-adapter.tsx"
  - "apps/web/src/routes/app-router-view.tsx"
  - "apps/web/src/routes/routes.ts"
  - "docs/agent-guide/crm.md"
  - "docs/agent-guide/documents.md"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(crm): give opened records and pipelines their own URLs

[#8344](https://github.com/macro-inc/macro/pull/8344), merged 2026-10-20.

## Symptom

_not recorded_

## Root cause

Clicking a company or person in Customers opened its details in place, but the URL stayed at `/app/companies`. The open record lived in a local signal, so browser Back left Customers instead of returning to the list, Forward could not reopen the record, and a reload lost it. Pipelines had a URL only as the list tab `sN.crm.tab=pipeline:<id>`, plus a `crm.pipeline`/`crm.seek` request that other views used to open one.

## Fix

Records and pipelines become child routes of Customers, following Mail, Channels, Calls and Tasks projects. List tabs (Companies, People, lists, hidden) stay in `sN.crm.tab`, as Mail, Home and Tasks keep theirs.

```
/app/companies                                   Companies list   (sN.crm.tab = people | list:<id> | hidden)
/app/companies/<company|contact>/<id>[/<tab>]    record opened from a list; carries the list's sN.crm.tab
/app/companies/pipeline/<id>                     pipeline
/app/companies/pipeline/<id>/<company|contact>/<id>[/<tab>]
```

`<tab>` is the record tab (team, emails, files, tasks, calls); Overview omits it, like a project's section path. Opening a record pushes its route. Records opened from inside a record (a contact on a company's Team tab, a person's company) push the leaf route and keep the breadcrumb trail in the entry's route state, as Drive does. A reload or shared link shows `<list> > <record>`. Returning to the list (breadcrumb, the record's own sidebar entry, a hidden company) walks back to the list's own entry when one precedes it, as Calls does. The list therefore remounts with its captured scroll position. Otherwise it pushes the list.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/crm-route.test.ts`
- `apps/web/src/features/crm/route-adapter.test.tsx`
- `apps/web/src/features/crm/route-views.test.tsx`
- `apps/web/src/features/crm/views/crm-workspace.test.tsx`
- `apps/web/src/features/crm/views/record-detail.test.tsx`

## Prior art

_not recorded_
