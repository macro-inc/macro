---
pr: 10742
title: "fix(projects): show a deleted project attachment as unavailable"
date: 2026-11-13
area: "projects"
crates:
  - "web"
paths:
  - "apps/web/src/features/projects/projects.test.tsx"
  - "apps/web/src/features/projects/queries/project-identity.ts"
severity: user-facing
source: backfilled
---

# fix(projects): show a deleted project attachment as unavailable

[#10742](https://github.com/macro-inc/macro/pull/10742), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

For a project the viewer can't load (deleted, or not shared with them), the GraphQL server answers `NOT_FOUND` next to a `user` object that simply lacks the non-null `initiative` field, and the project read passed that partial result to its mappers, which threw inside a memo with no nearby error boundary: a channel holding an attachment to such a project fell to the app's fatal error screen, and the project's own page showed "Could not load projects" in place of its header. The project read now treats a result without `initiative` as no data, so it settles as an error and the channel chip, task board, property pills and project page take their existing "Unavailable project" / "Project unavailable" states. The server returning partial data instead of nulling the parent is left as is here, since it applies to every non-null resolver error rather than only projects.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/projects/projects.test.tsx`

## Prior art

_not recorded_
