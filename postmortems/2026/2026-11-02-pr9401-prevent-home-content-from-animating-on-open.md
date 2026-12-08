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
source: enriched
---

# fix(layout): prevent home content from animating on open

[#9401](https://github.com/macro-inc/macro/pull/9401), merged 2026-11-02.

## Symptom

Opening Home could animate the main content from zero width.

## Root cause

`ViewShell` treated its first measurable sidebar state as a change across the responsive breakpoint.

## Fix

Settle the first measurable layout without the exit animation in `ViewShell.tsx`. Retain the last measured breakpoint while hidden so later resizes still animate.

## How it was found

_not recorded_

## Prevention

`ViewShell.test.tsx` covers unknown and zero initial widths.

## Prior art

None found.
