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
source: enriched
---

# fix(projects): show a deleted project attachment as unavailable

[#10742](https://github.com/macro-inc/macro/pull/10742), merged 2026-11-13.

## Symptom

A channel with a deleted or inaccessible project attachment could fall to the fatal error screen. The project page could also fail to show its unavailable state.

## Root cause

In `project-identity.ts`, partial GraphQL data with no `user.initiative` reached mappers that assumed the field existed.

## Fix

Treat missing `initiative` as no usable data in the authorized query path. The project consumers can then use their existing unavailable states.

## How it was found

_not recorded_

## Prevention

Add partial NOT_FOUND response coverage to `features/projects/projects.test.tsx`.

## Prior art

- [#9461](https://github.com/macro-inc/macro/pull/9461): Earlier change to authorization handling in cached project identity reads.
