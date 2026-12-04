---
pr: 8510
title: "fix(command): stop listing recent create options twice"
date: 2026-10-22
area: "command"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/core/create-menu-details.ts"
  - "apps/web/src/features/command/core/launcher-history.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/effect-worker-transport.test.ts"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(command): stop listing recent create options twice

[#8510](https://github.com/macro-inc/macro/pull/8510), merged 2026-10-22.

## Symptom

_not recorded_

## Root cause

The detailed create menu listed a recently used option twice. For example, searching "emai" with Email as a recent option showed two identical **Email** rows. `groupRecentCreateMenuItems` put recent options in a Recents section and also left them in their categories. `LauncherDetails` shows no section headers, so the two copies looked like a duplicate.

## Fix

- `apps/web/src/features/command/core/create-menu-details.ts`: recent options now appear only under Recents and are removed from their categories. This covers both the default view and search; recently used matches still sort first in search results. Both callers (`DetailsLauncher` and the details layout of `CreateMenuPreview`) render through `LauncherDetails`, so the fix covers both. I chose this over adding section headers to `LauncherDetails` because headers would be a visual design change.
- `launcher-history.test.ts`: the tests now expect each option to appear once.
- `docs/agent-guide/navigation.md`: documents that a recent choice appears only under Recents.
- `effect-worker-transport.test.ts`: fixes a flaky test that failed this PR's Test job. Under Node, Effect resumes fibers with `setImmediate`, which can fire after a `setTimeout(0)`. The tests assumed one timer tick (or the `setTimeout` that resolves `ready`) was enough for sends to leave Effect's buffer. They now wait for delivered frames with `vi.waitFor`. Slowing `setImmediate` reproduces the CI failure exactly; with this change, the tests pass under the same slowdown.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/command/core/launcher-history.test.ts`
- `apps/web/src/lib/graphql-cache/worker/effect-worker-transport.test.ts`

## Prior art

_not recorded_
