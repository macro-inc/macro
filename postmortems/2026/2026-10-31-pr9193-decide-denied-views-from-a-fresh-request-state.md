---
pr: 9193
title: "fix(access-requests): decide denied views from a fresh request state"
date: 2026-10-31
area: "access-requests"
crates:
  - "web"
paths:
  - "apps/web/src/features/access-requests/access-requests.test.tsx"
  - "apps/web/src/features/access-requests/access-requests.tsx"
  - "apps/web/src/features/access-requests/context/contracts.ts"
  - "apps/web/src/features/access-requests/primitives/direct-access-invite.test.ts"
  - "apps/web/src/features/access-requests/queries/source.test.tsx"
  - "apps/web/src/features/access-requests/queries/source.ts"
  - "apps/web/src/features/access-requests/tests/source.ts"
  - "apps/web/src/features/projects/project-unavailable.test.tsx"
  - "apps/web/src/features/projects/project-unavailable.tsx"
  - "apps/web/src/lib/core/component/TopBar/ShareButton.test.tsx"
  - "docs/agent-guide/documents.md"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: backfilled
---

# fix(access-requests): decide denied views from a fresh request state

[#9193](https://github.com/macro-inc/macro/pull/9193), merged 2026-10-31.

## Symptom

_not recorded_

## Root cause

When a viewer loses access while a document or project is open, the denied view reads the access-request state cached before the change (the Share trigger and the access-update bridge keep it warm). The project briefly showed "Project unavailable" or a stale "Access requested" row before the right view. The stale access level also enabled the direct-grants read, whose 403 left "Could not load access requests"; Retry could not clear it, because `refresh()` skips grants once the fresh state says there is no access. A deleted entity whose state refetch 404s kept the cached denied state, so Request access stayed on screen.

## Fix

The shared sharing source (`features/access-requests/queries/source.ts`) now answers three questions honestly, and the two denied screens decide from those answers:

- `loading()` is true until this mount's own state refetch lands, including one paused while offline (`(isFetching || isPaused) && !isFetchedAfterMount`); `useSharedAccessUpdates` uses the same `isFetchedAfterMount` test before it trusts a level. A cached state is still served through `state()`, so the Share dialog keeps showing it while it revalidates.
- `grants()` and `error()` report grant rows and failures only while grants are readable (access or review authority), so a viewer who lost access sees neither stale collaborators nor a stale error. `refresh()` decides whether to refetch grants from the refetch's own result rather than the store, and skips them when that refetch found the item deleted.
- `notFound()` is new on the `SharingSource` contract: the state read failed with `NOT_FOUND`.

`AccessDenied` (documents and projects) shows only "Loading access requests…" while loading, reloads on a grant only from a fresh state of an entity that still exists, and renders the existing not-found view for a deleted entity. `ProjectUnavailable` holds the project skeleton until the fresh state decides between the request view and its unavailable notice, and keeps that notice for a deleted project.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/access-requests/access-requests.test.tsx`
- `apps/web/src/features/access-requests/primitives/direct-access-invite.test.ts`
- `apps/web/src/features/access-requests/queries/source.test.tsx`
- `apps/web/src/features/access-requests/tests/source.ts`
- `apps/web/src/features/projects/project-unavailable.test.tsx`
- `apps/web/src/lib/core/component/TopBar/ShareButton.test.tsx`

## Prior art

_not recorded_
