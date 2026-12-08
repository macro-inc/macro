---
pr: 8702
title: "fix(layout): apply view shell resizes after observer delivery"
date: 2026-11-02
area: "layout"
crates:
  - "web"
paths:
  - "apps/web/src/components/view-shell/ViewShell.test.tsx"
  - "apps/web/src/components/view-shell/ViewShell.tsx"
  - "apps/web/src/components/view-shell/create-frame-width.test.ts"
  - "apps/web/src/components/view-shell/create-frame-width.ts"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: enriched
---

# fix(layout): apply view shell resizes after observer delivery

[#8702](https://github.com/macro-inc/macro/pull/8702), merged 2026-11-02.

## Symptom

Resizing a window or dragging a split could log an undelivered ResizeObserver notification error.

## Root cause

`ViewShell` applied width and breakpoint changes within observer delivery, causing observed descendants to lay out again in the same delivery.

## Fix

`createFrameWidth` measures immediately at mount, then coalesces observed widths on an animation frame. It cancels pending work on cleanup.

## How it was found

A dev channel-and-Home layout produced the error on five of twelve resize steps.

## Prevention

`apps/web/src/components/view-shell/create-frame-width.test.ts` checks initial measurement, frame timing, and cleanup.

## Prior art

- [#8174](https://github.com/macro-inc/macro/pull/8174): addressed earlier resize feedback in split layouts.
