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
source: backfilled
---

# fix(tabs): keep background desktop tabs mounted so switching is instant

[#9441](https://github.com/macro-inc/macro/pull/9441), merged 2026-11-03.

## Symptom

_not recorded_

## Root cause

Desktop tabs kept only the active tab mounted. Every switch restored the target layout through the router, so each pane remounted. That meant a loading flash and lost scroll, selection, and editor state each time. Opening a new tab tore down the current layout before the new one appeared.

## Fix

Switching no longer replaces the open panes; it **parks** them. The router takes parked panes out of the URL but keeps their histories. The split manager keeps their splits, and the split layout keeps their views mounted in a hidden layer.

```
before:  tab B → restoreLayout(B)  → A's panes removed, B's panes remount
after:   tab B → showLayout(B.panes) → A's panes parked (mounted, hidden), B's layer shown as-is

SplitLayout
 ├─ layer A  (absolute, invisible, content-visibility:hidden, inert)
 └─ layer B  (live: router.panes())
```

Background layers skip style, layout and paint, can't take focus or input, and don't show up for assistive tech. A tab that has never been opened (a Cmd+click background tab or one restored from storage) mounts the first time it is activated. Past five parked tabs, the least recently used unmounts and comes back from a capture.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/tab-layout/tests/tab-layers.test.tsx`
- `apps/web/src/components/app/tab-layout/tests/tab-manager.test.ts`
- `apps/web/src/lib/split-router/tests/layout.test.ts`

## Prior art

_not recorded_
