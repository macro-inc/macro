---
pr: 8533
title: "fix(navigation): release obsolete view state and diagnose native reloads"
date: 2026-10-22
area: "navigation"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/docs/native-reload-diagnostics.md"
  - "apps/web/src/components/app/split-layout/layoutManager.ts"
  - "apps/web/src/components/app/split-layout/splitFocusTracker.ts"
  - "apps/web/src/components/app/split-layout/tests/stacked-panes.test.ts"
  - "apps/web/src/observability/browser.test.ts"
  - "apps/web/src/observability/browser.ts"
  - "apps/web/src/observability/document-lifecycle.test.ts"
  - "apps/web/src/observability/document-lifecycle.ts"
  - "apps/web/src/observability/native-diagnostics.ts"
  - "apps/web/src/observability/native-lifecycle.ts"
  - "apps/web/src/observability/navigation-lifecycle.ts"
  - "docs/agent-guide/search.md"
severity: user-facing
source: backfilled
---

# fix(navigation): release obsolete view state and diagnose native reloads

[#8533](https://github.com/macro-inc/macro/pull/8533), merged 2026-10-22.

## Symptom

_not recorded_

## Root cause

Navigation retained every split-event payload and saved view state after its history entry was replaced, discarded, or closed. Search snapshots can include loaded result lists, so obsolete navigation state remained reachable for the document's lifetime.

A controlled Chromium run with the real layout manager and router retained 100/100 synthetic 1 MiB snapshots after replacing their entries; the fix retained 0/100 after garbage collection. Back/Forward restoration also passed in Chromium and WebKit. This demonstrates the retention bug, not production memory usage or the cause of the reported iOS renderer restarts.

## Fix

- Keep only the latest split event and release saved state with its router entry. Preserve snapshots for reachable Back/Forward history.
- Persist a content-free document lifecycle checkpoint and report the previous checkpoint on native startup, including visibility, observed pagehide, and navigation/pane/history/saved-state counts.
- Coalesce navigation checkpoints within a JavaScript turn; add no polling, native IPC, or unload-time network export.
- Validate stored checkpoints, expire stale evidence, and clear checkpoint ownership and callbacks on logout. These frontend diagnostics work on older native binaries.
- Keep frontend checkpoint documentation in `apps/web/docs`; this PR changes no native files, contracts, or release floors.
- Cover replacement, closed panes, discarded forward history, restoration, storage failures, and document/logout ownership; update navigation and diagnostic guidance.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/split-layout/tests/stacked-panes.test.ts`
- `apps/web/src/observability/browser.test.ts`
- `apps/web/src/observability/document-lifecycle.test.ts`

## Prior art

_not recorded_
