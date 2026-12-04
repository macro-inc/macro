---
pr: 9569
title: "fix(tabs): let one entity open in several desktop tabs"
date: 2026-11-11
area: "tabs"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/createPreviewSelectionGuard.test.tsx"
  - "apps/web/src/components/app/createPreviewSelectionGuard.ts"
  - "apps/web/src/components/app/split-layout/contentInstanceRegistry.ts"
  - "apps/web/src/components/app/split-layout/layoutManager.ts"
  - "apps/web/src/components/app/tab-layout/DesktopTabsController.tsx"
  - "apps/web/src/components/app/tab-layout/browser-test/fixture.tsx"
  - "apps/web/src/components/app/tab-layout/browser-test/index.html"
  - "apps/web/src/components/app/tab-layout/browser-test/playwright.config.ts"
  - "apps/web/src/components/app/tab-layout/browser-test/same-entity.browser.e2e.ts"
  - "apps/web/src/components/app/tab-layout/browser-test/stand-ins/block-effect-runner.tsx"
  - "apps/web/src/components/app/tab-layout/browser-test/stand-ins/block-loader.tsx"
  - "apps/web/src/components/app/tab-layout/browser-test/stand-ins/split-panel.tsx"
  - "apps/web/src/components/app/tab-layout/browser-test/vite.config.ts"
  - "apps/web/src/components/app/tab-layout/tab-manager.ts"
  - "apps/web/src/components/app/tab-layout/tests/tab-layers.test.tsx"
  - "apps/web/src/components/app/tab-layout/tests/tab-manager.test.ts"
  - "apps/web/src/lib/core/orchestrator.test.tsx"
  - "apps/web/src/lib/core/orchestrator.tsx"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(tabs): let one entity open in several desktop tabs

[#9569](https://github.com/macro-inc/macro/pull/9569), merged 2026-11-11.

## Symptom

_not recorded_

## Root cause

Users could not open something on desktop if another tab already had it open. Inline previews showed a "Content already open" toast (or, since #9548, switched to the other tab), and routed documents opened into a pane reading "Content already open." The expected behavior is two independent copies, one per tab.

MACRO-4740

## Fix

Two checks treated the whole window as one surface, though only one tab is ever live:

```
open X while a background tab shows X
  guard / findOpenView   the parked preview still held X     -> toast or tab switch
  orchestrator           one instance per (type, id)         -> placeholder pane
```

Parked splits now hold no content, and the orchestrator keys managed blocks and handles by the live tab, so each tab mounts its own instance. `getBlockHandle` waits for the live tab's instance, so navigation can't land on a hidden copy. The first tab stays unscoped, which keeps already mounted panes in place when tabs turn on. With tabs off the scope is undefined and nothing changes.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/createPreviewSelectionGuard.test.tsx`
- `apps/web/src/components/app/tab-layout/browser-test/fixture.tsx`
- `apps/web/src/components/app/tab-layout/browser-test/index.html`
- `apps/web/src/components/app/tab-layout/browser-test/playwright.config.ts`
- `apps/web/src/components/app/tab-layout/browser-test/same-entity.browser.e2e.ts`
- `apps/web/src/components/app/tab-layout/browser-test/stand-ins/block-effect-runner.tsx`
- `apps/web/src/components/app/tab-layout/browser-test/stand-ins/block-loader.tsx`
- `apps/web/src/components/app/tab-layout/browser-test/stand-ins/split-panel.tsx`
- `apps/web/src/components/app/tab-layout/browser-test/vite.config.ts`
- `apps/web/src/components/app/tab-layout/tests/tab-layers.test.tsx`
- `apps/web/src/components/app/tab-layout/tests/tab-manager.test.ts`
- `apps/web/src/lib/core/orchestrator.test.tsx`

## Prior art

_not recorded_
