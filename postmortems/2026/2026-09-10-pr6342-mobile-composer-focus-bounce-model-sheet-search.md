---
pr: 6342
title: "fix(agent): mobile composer focus bounce; model sheet search and Auto dedupe"
date: 2026-09-10
area: "agent"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/mobile/MobileSplitContainer.tsx"
  - "apps/web/src/features/block-agent/debug/Gallery.tsx"
  - "apps/web/src/features/block-agent/ui/AgentInput.tsx"
  - "apps/web/src/features/block-agent/ui/AgentModelSelector.tsx"
  - "apps/web/src/features/block-agent/ui/model-groups.test.ts"
  - "apps/web/src/features/block-agent/ui/model-groups.ts"
severity: user-facing
source: backfilled
---

# fix(agent): mobile composer focus bounce; model sheet search and Auto dedupe

[#6342](https://github.com/macro-inc/macro/pull/6342), merged 2026-09-10.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Two mobile agent-session fixes, frontend only. (The shared rename dialog work that was here earlier was pulled out; agent sessions should join the entity union first, in a separate PR.)

## How it was found

_not recorded_

## Prevention

- Reproduced the create-flow remount in emulated touch Chrome against a local stack with a `MutationObserver` on `#agent-input-text-area`: before, the composer detached and `activeElement` fell to `BODY` at the moment the URL swapped placeholder → real id; after, it stays mounted and focused.
- Verified the tap handler paths in emulation: padding taps are cancelled and end with the editor focused, taps on the contenteditable and on buttons are not cancelled. The keyboard staying up needs a real-device tap to confirm.
- Model sheet on `/component/agent-ui`: single "Auto" row, no "Auto" heading, search filters (`opus` → two rows), empty state renders.
- `just check`, `tsc --noEmit`, and the block-agent / split-layout vitest suites pass. New unit tests in `model-groups.test.ts`.

## Prior art

_not recorded_
