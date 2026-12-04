---
pr: 9401
title: "fix(layout): prevent home content from animating on open"
date: 2026-11-02
area: "layout"
crates:
  - "web"
paths:
  - "apps/web/src/components/view-shell/README.md"
  - "apps/web/src/components/view-shell/ViewShell.test.tsx"
  - "apps/web/src/components/view-shell/ViewShell.tsx"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(layout): prevent home content from animating on open

[#9401](https://github.com/macro-inc/macro/pull/9401), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

Opening Home could animate the main content from zero width because the first measurable layout was treated as a responsive breakpoint change.

## Fix

- Settle the first measurable sidebar layout without animation.
- Retain the last measured breakpoint while a view is hidden, preserving later resize motion and interrupted-exit cleanup.
- Add regression coverage for unknown and zero initial widths, and document the initial-layout behavior.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/view-shell/ViewShell.test.tsx`

## Prior art

_not recorded_
