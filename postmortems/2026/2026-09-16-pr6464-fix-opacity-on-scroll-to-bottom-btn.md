---
pr: 6464
title: "fix(channel): fix opacity on scroll to bottom btn"
date: 2026-09-16
area: "channel"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-agent/component/Transcript.test.tsx"
  - "apps/web/src/features/channel/Channel/ScrollToBottomOverlay.tsx"
  - "apps/web/src/features/channel/Channel/tests/scroll-to-bottom-overlay.test.ts"
severity: user-facing
source: enriched
---

# fix(channel): fix opacity on scroll to bottom btn

[#6464](https://github.com/macro-inc/macro/pull/6464), merged 2026-09-16.

## Symptom

_not recorded_

## Root cause

The scroll-to-bottom button used its surface style without a surrounding UI layer.

## Fix

`apps/web/src/features/channel/Channel/ScrollToBottomOverlay.tsx` wraps the button in
`Layer` at depth 3 and adjusts the shape and overlay styling. The button retains its
scroll callback.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/block-agent/component/Transcript.test.tsx` adds the layer to its
UI mock. The diff removes
`apps/web/src/features/channel/Channel/tests/scroll-to-bottom-overlay.test.ts`.

## Prior art

None found.
