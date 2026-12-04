---
pr: 12393
title: "fix(desktop): keep the Drive header's New and Search on screen in a narrow window"
date: 2026-11-28
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/features/drive-view/views/drive-filter-menu.tsx"
  - "apps/web/src/features/drive-view/views/drive-header.tsx"
  - "apps/web/tests/native/README.md"
  - "apps/web/tests/native/fixtures/server.ts"
  - "apps/web/tests/native/runner.ts"
  - "docs/agent-guide/files.md"
  - "docs/agent-guide/ui-conventions.md"
severity: user-facing
source: enriched
---

# fix(desktop): keep the Drive header's New and Search on screen in a narrow window

[#12393](https://github.com/macro-inc/macro/pull/12393), merged 2026-11-28.

## Symptom

In a narrow desktop window, Drive's Search and New controls could be clipped beyond the
header edge.

## Root cause

The Drive header kept Sort and Filter mounted at their usual widths as room ran out.

## Fix

`apps/web/src/features/drive-view/views/drive-header.tsx` uses `createLabelCollapse` to
hide Sort and then Filter before Search and New overflow. It restores the controls when
the window widens.

## How it was found

The native smoke check reproduced the clipping at 360px.

## Prevention

`apps/web/tests/native/runner.ts` checks Drive header containment from 440px to 320px
and restoration at larger widths.

## Prior art

None found.
