---
pr: 10887
title: "fix(calls): keep participants visible when a call opens in a narrow split"
date: 2026-11-22
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Call/CallOverlay.tsx"
  - "apps/web/src/features/channel/Call/chat/components/CallChatPanel.tsx"
  - "apps/web/src/features/channel/Call/discussion/browser-test/call-thread.browser.e2e.ts"
  - "apps/web/src/features/channel/Call/primitives/create-call-panel.ts"
  - "apps/web/src/features/channel/Call/tests/create-call-panel.test.ts"
severity: user-facing
source: enriched
---

# fix(calls): keep participants visible when a call opens in a narrow split

[#10887](https://github.com/macro-inc/macro/pull/10887), merged 2026-11-22.

## Symptom

The automatically opened call chat panel hid participants in narrow desktop splits.

## Root cause

`CallOverlay` opened the default panel even when the available width forced it to overlay the stage.

## Fix

Wait until the call area is at least 800 pixels wide before auto-opening. Keep manual opening available and retain an auto-opened panel once the viewer interacts with it.

## How it was found

_not recorded_

## Prevention

Updated `channel/Call/tests/create-call-panel.test.ts`.

## Prior art

None found.
