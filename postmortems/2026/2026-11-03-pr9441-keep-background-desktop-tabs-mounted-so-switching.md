---
pr: 9441
title: "fix(tabs): keep background desktop tabs mounted so switching is instant"
date: 2026-11-03
area: "tabs"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/split-layout/SplitLayout.tsx"
  - "apps/web/src/components/app/split-layout/layers.ts"
  - "apps/web/src/components/app/split-layout/layoutManager.ts"
  - "apps/web/src/components/app/tab-layout/tab-manager.ts"
  - "apps/web/src/components/app/tab-layout/tests/tab-layers.test.tsx"
  - "apps/web/src/components/app/tab-layout/tests/tab-manager.test.ts"
  - "apps/web/src/lib/split-router/README.md"
  - "apps/web/src/lib/split-router/index.ts"
  - "apps/web/src/lib/split-router/panes/diff.ts"
  - "apps/web/src/lib/split-router/panes/panes.ts"
  - "apps/web/src/lib/split-router/router/create-router.ts"
  - "apps/web/src/lib/split-router/router/layout.ts"
  - "apps/web/src/lib/split-router/tests/layout.test.ts"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(tabs): keep background desktop tabs mounted so switching is instant

[#9441](https://github.com/macro-inc/macro/pull/9441), merged 2026-11-03.

## Symptom

Switching desktop tabs showed a loading flash and lost scroll, selection, or editor state.

## Root cause

The tab manager restored the incoming router layout on each switch and only kept the active layout mounted.

## Fix

The split router parks hidden panes with their histories, and `SplitLayout.tsx` keeps their views mounted in inert layers. The tab manager evicts the least recently used layer after five parked tabs.

## How it was found

_not recorded_

## Prevention

`apps/web/src/components/app/tab-layout/tests/tab-layers.test.tsx`, `tab-manager.test.ts`, and `apps/web/src/lib/split-router/tests/layout.test.ts` cover retained layers and layout changes.

## Prior art

None found.
