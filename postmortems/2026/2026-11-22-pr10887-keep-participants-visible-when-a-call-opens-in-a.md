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
source: backfilled
---

# fix(calls): keep participants visible when a call opens in a narrow split

[#10887](https://github.com/macro-inc/macro/pull/10887), merged 2026-11-22.

## Symptom

_not recorded_

## Root cause

https://macro.com/app/task/01a1e554-acec-7335-a1fd-339243696565 (Macro agent session: https://macro.com/app/agent/49d8a1a6-0adb-584c-8bb2-cf10e9276226)

## Fix

On desktop, the call side panel's automatic open (Chat, for channel calls) now waits until the docked panel fits (call area ≥ 800px), so a call in a narrow split shows its participants; opening the panel by hand works at any width. Once the viewer focuses, presses or switches tabs in an auto-opened panel it becomes theirs and stays open if the call later narrows; phone hosts are unchanged.

## How it was found

_not recorded_

## Prevention

- Added `create-call-panel.test.ts` (held while narrow, shown when wide, explicit open/close and claimed panels unaffected).
- Full-host call browser tests (`CALL_FULL_HOST=true`) updated: the narrow overlay cases now assert the stage is visible and the panel hidden before opening it explicitly; the docked-width threshold test passes unchanged. All pass on desktop and phone, except `keeps its scroll across tabs: history=true`, which fails identically on main (pre-existing).
- Screenshots below are from the call browser harness at 640px.

Before (640px): the call opens on chat, covering the participants


After (640px): participants visible; the panel opens from the chat button

## Prior art

_not recorded_
