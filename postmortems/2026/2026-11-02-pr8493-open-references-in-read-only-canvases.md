---
pr: 8493
title: "fix(canvas): open references in read-only canvases"
date: 2026-11-02
area: "canvas"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-canvas/browser-test/document-preview.tsx"
  - "apps/web/src/features/block-canvas/browser-test/reference.e2e.ts"
  - "apps/web/src/features/block-canvas/browser-test/reference.fixture.tsx"
  - "apps/web/src/features/block-canvas/browser-test/reference.html"
  - "apps/web/src/features/block-canvas/browser-test/reference.playwright.config.ts"
  - "apps/web/src/features/block-canvas/browser-test/reference.vite.config.ts"
  - "apps/web/src/features/block-canvas/views/canvas-read-only-view.tsx"
  - "docs/agent-guide/canvas.md"
  - "docs/agent-guide/documents.md"
severity: user-facing
source: backfilled
---

# fix(canvas): open references in read-only canvases

[#8493](https://github.com/macro-inc/macro/pull/8493), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

Clicking a document reference inside a read-only canvas did nothing. Canvas
camera handling intercepted pointer events before the reference button could
receive a click.

## Fix

The read-only graphics surface ignores pointer events that start on interactive
controls inside canvas items. It continues to handle pointer events on the rest
of each item.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-canvas/browser-test/document-preview.tsx`
- `apps/web/src/features/block-canvas/browser-test/reference.e2e.ts`
- `apps/web/src/features/block-canvas/browser-test/reference.fixture.tsx`
- `apps/web/src/features/block-canvas/browser-test/reference.html`
- `apps/web/src/features/block-canvas/browser-test/reference.playwright.config.ts`
- `apps/web/src/features/block-canvas/browser-test/reference.vite.config.ts`

## Prior art

_not recorded_
