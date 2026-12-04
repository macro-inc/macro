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
source: enriched
---

# fix(calls): preserve pinned tiles in the mini-player

[#10739](https://github.com/macro-inc/macro/pull/10739), merged 2026-11-14.

## Symptom

A pinned participant or screen in a full call did not stay pinned when the floating mini-player opened.

## Root cause

The mini-player used its own active-speaker selection independently of the full call's pin.

## Fix

`CallContext.tsx` supplies one call-owned pin shared by the stage and the mini-player. `call-mini-player-selection.ts` distinguishes participant and screen pins and resumes automatic selection when the pin clears or disappears.

## How it was found

_not recorded_

## Prevention

The call unit tests cover pin selection and lifecycle. `apps/web/src/features/channel/Call/discussion/browser-test/mini-player.browser.e2e.ts` adds full-call coverage across layouts.

## Prior art

None found.
