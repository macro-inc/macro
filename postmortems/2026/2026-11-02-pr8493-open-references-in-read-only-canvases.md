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
source: enriched
---

# fix(canvas): open references in read-only canvases

[#8493](https://github.com/macro-inc/macro/pull/8493), merged 2026-11-02.

## Symptom

Clicking a reference title in a read-only canvas did not open its document.

## Root cause

Canvas camera handling intercepted pointer input before the reference button could receive its click.

## Fix

`canvas-read-only-view.tsx` supplies `ignoreTarget` for interactive controls within graphics items. Reference controls receive their click while the rest of each item still accepts canvas input.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/block-canvas/browser-test/reference.e2e.ts` verifies reference clicks in read-only and editable canvases.

## Prior art

None found.
