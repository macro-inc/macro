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
source: enriched
---

# fix(command): stop listing recent create options twice

[#8510](https://github.com/macro-inc/macro/pull/8510), merged 2026-10-22.

## Symptom

A recently used creation option could appear twice in the detailed create menu.

## Root cause

`groupRecentCreateMenuItems` added an item to Recents while leaving it in its regular category. `LauncherDetails` showed both without section headers.

## Fix

`create-menu-details.ts` removes recent items from the categories before grouping. They still appear first in the default and search views.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/command/core/launcher-history.test.ts` updates the expected grouping.

## Prior art

None found.
