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
source: enriched
---

# fix(access-requests): decide denied views from a fresh request state

[#9193](https://github.com/macro-inc/macro/pull/9193), merged 2026-10-31.

## Symptom

After access was revoked, document and project views could show stale request state or an access requests error. A deleted entity could still offer Request access.

## Root cause

The sharing source made decisions from cached state before the mount's refetch finished. A stale access level also enabled a direct-grants read that received a 403.

## Fix

`features/access-requests/queries/source.ts` distinguishes loading, fresh access state, and not found. `access-requests.tsx` and `project-unavailable.tsx` wait for fresh state before rendering the denied view.

## How it was found

_not recorded_

## Prevention

`queries/source.test.tsx`, `access-requests.test.tsx`, and `project-unavailable.test.tsx` cover fresh state and unavailable views.

## Prior art

- [#9191](https://github.com/macro-inc/macro/pull/9191): Added Request access for inaccessible projects.
