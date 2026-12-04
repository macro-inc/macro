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
source: backfilled
---

# fix(layout): apply view shell resizes after observer delivery

[#8702](https://github.com/macro-inc/macro/pull/8702), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

After #8174, dragging a split or resizing the window still logged `ResizeObserver loop completed with undelivered notifications` on dev. With a channel open beside Home, this happened on 5 of 12 drag and resize steps. `ViewShell` set its width, and with it the narrow/wide breakpoint, synchronously inside observer delivery. That re-laid out composers, scrollers and virtualizers that had already been observed in the same delivery.

## Fix

- `createFrameWidth` reads the ViewShell root's width when it mounts, so the first layout is correct. Later observed widths are applied on the next animation frame, coalesced, and cancelled on cleanup.
- Unit tests cover the timing.
- The navigation agent guide gets a resize check.

Verified against dev at localhost:
- Channel + Home split: 5 → 0 errors.
- Home + Home split: 0 errors.
- Drive + Home split: 8 → 3 errors. The remaining 3 come from `virtua`'s internal observer, which is out of scope.
- Breakpoints still switch narrow ↔ wide, and a narrow split mounts narrow.

[MACRO-4061](https://macro.com/app/task/01a16b4e-d16a-7f9b-a93c-7badf3c143dc) · Follow-up to #8174

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/view-shell/ViewShell.test.tsx`
- `apps/web/src/components/view-shell/create-frame-width.test.ts`

## Prior art

_not recorded_
