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
source: enriched
---

# fix(projects): offer Request access on a project without access

[#9191](https://github.com/macro-inc/macro/pull/9191), merged 2026-10-30.

## Symptom

A viewer without project access saw Project unavailable and Try again, with no request action.

## Root cause

The project detail error state did not consult the access-request state used by denied document routes.

## Fix

The detail view uses `project-unavailable.tsx` to load sharing state and offer a request for a live project with denied access. Deleted projects retain the retry state.

## How it was found

_not recorded_

## Prevention

`projects/project-unavailable.test.tsx` checks the denied-project view.

## Prior art

None found.
