---
pr: 8549
title: "fix(web): release unmounted editor and list state"
date: 2026-10-23
area: "web"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/next-soup/soup-view/use-soup-navigation-hotkeys.test.ts"
  - "apps/web/src/features/next-soup/soup-view/use-soup-navigation-hotkeys.ts"
  - "apps/web/src/features/next-soup/soup-view/use-soup-view-hotkeys.ts"
  - "apps/web/src/features/scheduling/queries/source.test.ts"
  - "apps/web/src/features/scheduling/queries/source.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/builder/MarkdownShell.test.tsx"
  - "apps/web/src/lib/queries/agent-session/preview.test.ts"
  - "apps/web/src/lib/queries/agent-session/preview.ts"
  - "docs/agent-guide/channels.md"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(web): release unmounted editor and list state

[#8549](https://github.com/macro-inc/macro/pull/8549), merged 2026-10-23.

## Symptom

_not recorded_

## Root cause

Navigating away from editors and lists could retain their component state. Heap inspection found persistent navigation callbacks retaining a departed list and cached query callbacks closing over component accessors. These paths add memory pressure in the iOS app.

## Fix

- Isolate persistent list navigation and Escape callbacks from mounted-view closures; clear the virtualizer accessor on unmount while preserving detail navigation and paging.
- Build preview and scheduling query callbacks from resolved request values in module scope, preserving existing cache retention and query behavior.
- Add unit regressions for retired editor subscriptions, list virtualizer cleanup, and cached requests keeping their original session, owner, and date range. Editor initialization uses the shared owner-aware connection helper.
- Update cleanup and navigation guidance.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/next-soup/soup-view/use-soup-navigation-hotkeys.test.ts`
- `apps/web/src/features/scheduling/queries/source.test.ts`
- `apps/web/src/lib/core/component/LexicalMarkdown/builder/MarkdownShell.test.tsx`
- `apps/web/src/lib/queries/agent-session/preview.test.ts`

## Prior art

_not recorded_
