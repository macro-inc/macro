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
source: enriched
---

# fix(navigation): release obsolete view state and diagnose native reloads

[#8533](https://github.com/macro-inc/macro/pull/8533), merged 2026-10-22.

## Symptom

Replacing, discarding, or closing navigation entries retained obsolete view snapshots, including search results.

## Root cause

The split event tracker kept old event payloads and the router did not release saved view state when its entries became unreachable.

## Fix

Keep the latest split event and release saved state with obsolete entries while preserving reachable history. Add a content-free lifecycle checkpoint and recover it on native startup to diagnose reloads.

## How it was found

A Chromium reproduction using the real router showed replaced synthetic snapshots remaining reachable.

## Prevention

`apps/web/src/components/app/split-layout/tests/stacked-panes.test.ts` and the observability tests cover navigation cleanup and lifecycle reporting.

## Prior art

- [#8354](https://github.com/macro-inc/macro/pull/8354): It added earlier diagnostics for native WebView reloads.
