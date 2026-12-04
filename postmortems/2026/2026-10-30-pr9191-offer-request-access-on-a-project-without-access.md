---
pr: 9191
title: "fix(projects): offer Request access on a project without access"
date: 2026-10-30
area: "projects"
crates:
  - "web"
paths:
  - "apps/web/src/features/access-requests/access-requests.tsx"
  - "apps/web/src/features/projects/project-detail.tsx"
  - "apps/web/src/features/projects/project-unavailable.test.tsx"
  - "apps/web/src/features/projects/project-unavailable.tsx"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: backfilled
---

# fix(projects): offer Request access on a project without access

[#9191](https://github.com/macro-inc/macro/pull/9191), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Opening a project without access showed only "Project unavailable" and Try again, while documents offer Request access. When the project read fails, the detail view now loads the project's access-request state and, for a live project the viewer has no access to, shows the same denied view documents use (`AccessDenied`, now shared with `DocumentAccessDenied`); a deleted project, whose request state 404s, keeps the unavailable notice. A granted request reloads the project in place, falling back to the notice if that reload still fails, and Try again retries both the project and its request state.

The shared sharing source still serves state cached before an access change, so losing access while a project is open can briefly show the notice or a stale grants error; that source backs every entity's Share flow and is left to a separate change.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/projects/project-unavailable.test.tsx`

## Prior art

_not recorded_
