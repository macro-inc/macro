---
pr: 10739
title: "fix(calls): preserve pinned tiles in the mini-player"
date: 2026-11-14
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channel/Call/CallContext.tsx"
  - "apps/web/src/features/channel/Call/CallOverlay.tsx"
  - "apps/web/src/features/channel/Call/core/call-layout.ts"
  - "apps/web/src/features/channel/Call/core/call-mini-player.ts"
  - "apps/web/src/features/channel/Call/discussion/browser-test/call-overlay-state.tsx"
  - "apps/web/src/features/channel/Call/discussion/browser-test/call-overlay.tsx"
  - "apps/web/src/features/channel/Call/discussion/browser-test/mini-player.browser.e2e.ts"
  - "apps/web/src/features/channel/Call/discussion/browser-test/overlay.vite.config.ts"
  - "apps/web/src/features/channel/Call/discussion/browser-test/playwright.config.ts"
  - "apps/web/src/features/channel/Call/primitives/call-mini-player-selection.ts"
  - "apps/web/src/features/channel/Call/primitives/create-call-pin.ts"
  - "apps/web/src/features/channel/Call/primitives/create-call-stage.ts"
  - "apps/web/src/features/channel/Call/tests/call-mini-player-selection.test.ts"
  - "apps/web/src/features/channel/Call/tests/call-overlay-muted.test.tsx"
  - "apps/web/src/features/channel/Call/tests/create-call-pin.test.ts"
  - "apps/web/src/features/channel/Call/views/CallMiniPlayer.tsx"
  - "docs/agent-guide/calls.md"
severity: user-facing
source: backfilled
---

# fix(calls): preserve pinned tiles in the mini-player

[#10739](https://github.com/macro-inc/macro/pull/10739), merged 2026-11-14.

## Symptom

_not recorded_

## Root cause

The floating call player followed active speakers even after a participant
or screen was pinned in the full call view.

## Fix

- Share one call-owned pin between the stage and mini-player, independent of
  the saved layout.
- Keep participant and screen pins distinct, and resume automatic selection
  immediately after unpinning or losing the pinned source.
- Retain the existing unpinned share/speaker priority and speaker hold.
- Add selection, lifecycle, and full-call browser regressions across all four
  layouts, and document the behavior.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Call/discussion/browser-test/call-overlay-state.tsx`
- `apps/web/src/features/channel/Call/discussion/browser-test/call-overlay.tsx`
- `apps/web/src/features/channel/Call/discussion/browser-test/mini-player.browser.e2e.ts`
- `apps/web/src/features/channel/Call/discussion/browser-test/overlay.vite.config.ts`
- `apps/web/src/features/channel/Call/discussion/browser-test/playwright.config.ts`
- `apps/web/src/features/channel/Call/tests/call-mini-player-selection.test.ts`
- `apps/web/src/features/channel/Call/tests/call-overlay-muted.test.tsx`
- `apps/web/src/features/channel/Call/tests/create-call-pin.test.ts`

## Prior art

_not recorded_
