---
pr: 10590
title: "fix(projects): one full project read per view, no polling"
date: 2026-11-13
area: "projects"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/docs/graphql-normalized-cache-plan.md"
  - "apps/web/src/features/projects/context/projects-context.tsx"
  - "apps/web/src/features/projects/project-breadcrumb.tsx"
  - "apps/web/src/features/projects/project-detail.tsx"
  - "apps/web/src/features/projects/project-share.test.tsx"
  - "apps/web/src/features/projects/projects.test.tsx"
  - "apps/web/src/features/projects/queries/project-revalidation.test.ts"
  - "apps/web/src/features/projects/queries/project-revalidation.ts"
  - "apps/web/src/features/projects/queries/project-sources.ts"
  - "apps/web/src/features/projects/views/create-project.test.tsx"
  - "apps/web/src/features/projects/views/project-entity-action.test.tsx"
  - "apps/web/src/features/projects/views/project-tasks-list.test.tsx"
  - "apps/web/src/features/projects/views/project-tasks-list.tsx"
  - "apps/web/src/features/projects/views/project-workspace.test.tsx"
  - "apps/web/src/features/projects/views/project-workspace.tsx"
  - "apps/web/src/features/projects/views/projects-collection.test.tsx"
  - "apps/web/src/features/tasks-view/route-views.tsx"
  - "apps/web/src/lib/i18n/locales/en/tabs.ts"
  - "apps/web/src/lib/service-clients/service-storage/initiative.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/initiative.ts"
severity: user-facing
source: backfilled
---

# fix(projects): one full project read per view, no polling

[#10590](https://github.com/macro-inc/macro/pull/10590), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

Opening a project sent its full read, `Initiative`, several times in the first seconds. On the server that read checks access to every task in the project. After that every open project read itself again every 30 s and on every window focus, for as long as the tab stayed open, hidden or not. In production that comes to about 312,600 `Initiative` calls a week, about 90 per project pageview (Datadog APM trace metrics, 7 days to 2026-11-12).

The extra reads came from these senders:

- The route breadcrumb mounted its own full project read beside the page's.
- The Tasks section built a second full read of the project the page already held.
- Each registered read polled every 30 s, hidden tabs included, and read again on every window focus. The poll was there to catch permission and membership changes that no push reports.
- `EnsureInitiativeDescriptionSurface` went through the normalized cache. As a mutation, it marked any project read in flight as obsolete, and the cache then sent that read again.

## Fix

```
                 before                               after
page             Initiative, polled every 30 s        Initiative, read once
route breadcrumb Initiative, polled every 30 s        InitiativeIdentity (name, icon, permission; no task walk)
Tasks section    Initiative, polled every 30 s        the page's read
window focus     reads every open project again       nothing
hidden tab       polls keep going                     nothing
```

An open project is read again only when the activity registry revalidates it, as before: an activity push, the Soup websocket connecting or reconnecting, or one of the app's own project writes. Nothing reads it on a timer or on focus any more.

**Consequence:** a share, unshare, or channel/team membership change no longer reaches an open project until it is reopened or another push arrives. Until then the viewer keeps the project as last read: a viewer who lost access still sees it, and one who gained more sees their old permission. The server still checks every write, so a stale permission can't change anything it no longer allows. Pushing access changes to open projects is a separate change.

Measured on the local `projperf` stack, main at `37d49af5c4` against this branch on the same commit, with the Soup websocket connected and each project route open 65 s visible, 70 s hidden and 40 s visible again: full `Initiative` reads went 15 → 2 on the overview, 19 → 2 on the Tasks section and 15 → 2 on a task opened inside the project, and project requests while the tab was hidden 16 → 0 across the three. The branch's two reads are the first read and the one the websocket's first connect starts (the separate first-connect fix); past the first 3 s it sent no project request. The Tasks list's own query went 25 → 7 and 25 → 9 on those routes. All tasks and Home send the same project reads in both builds.

Proof page, with the request timelines, the other surfaces that read projects, and a failing-before test for each sender: https://claude.ai/artifact/KPEFzeBL2poLqg5UWB7TfE

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/projects/project-share.test.tsx`
- `apps/web/src/features/projects/projects.test.tsx`
- `apps/web/src/features/projects/queries/project-revalidation.test.ts`
- `apps/web/src/features/projects/views/create-project.test.tsx`
- `apps/web/src/features/projects/views/project-entity-action.test.tsx`
- `apps/web/src/features/projects/views/project-tasks-list.test.tsx`
- `apps/web/src/features/projects/views/project-workspace.test.tsx`
- `apps/web/src/features/projects/views/projects-collection.test.tsx`
- `apps/web/src/lib/service-clients/service-storage/initiative.test.ts`

## Prior art

_not recorded_
