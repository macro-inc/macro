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
source: enriched
---

# fix(tabs): let one entity open in several desktop tabs

[#9569](https://github.com/macro-inc/macro/pull/9569), merged 2026-11-11.

## Symptom

Opening an entity already displayed in another desktop tab could jump to that tab or show Content already open.

## Root cause

The preview guard treated parked preview claims as live, and the orchestrator keyed managed instances by entity across the whole window.

## Fix

Keep parked splits from holding active content claims and scope managed block instances and handles by the live tab. Resolve navigation against that tab's handle so each tab can open its own copy.

## How it was found

_not recorded_

## Prevention

Update preview guard, tab manager and orchestrator tests and add a two-tab browser regression under `components/app/tab-layout/browser-test`.

## Prior art

- [#9441](https://github.com/macro-inc/macro/pull/9441): Earlier change to keep desktop tabs mounted while parked.
- [#9548](https://github.com/macro-inc/macro/pull/9548): Previous handling switched to the tab with the existing entity.
