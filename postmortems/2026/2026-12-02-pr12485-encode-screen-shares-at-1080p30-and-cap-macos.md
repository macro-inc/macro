---
pr: 12485
title: "fix(calls): encode screen shares at 1080p30 and cap macOS capture size"
date: 2026-12-02
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Call/desktop-screen-capture.ts"
  - "apps/web/src/features/channel/Call/screen-share.ts"
  - "apps/web/src/features/channel/Call/tests/desktop-screen-capture.test.ts"
  - "apps/web/src/features/channel/Call/tests/screen-share.test.ts"
severity: user-facing
source: backfilled
---

# fix(calls): encode screen shares at 1080p30 and cap macOS capture size

[#12485](https://github.com/macro-inc/macro/pull/12485), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

MACRO-6774: https://macro.com/app/task/01a22d58-7946-7353-959b-21d3da0f6a69 (Macro agent session: https://macro.com/app/agent/79d4fe08-34b4-55de-816c-84c1c49a23b2)

## Fix

Screen shares now encode at LiveKit's 1080p30 preset (5 Mbps) instead of its 1080p15 default (2.5 Mbps), with a `detail` content hint, and the macOS app caps its capture's long side at 1920 px instead of capturing well above the encoded size. It also turns on dynacast and records each share's captured width, height and frame rate on the `call.media.screen_share` span.

## How it was found

_not recorded_

## Prevention

- Added a test for the macOS capture constraints. Updated the screen share and controller tests for the content hint, the span attributes, the encoding and dynacast.
- All tests in `features/channel/Call` pass (388), as do `just check` and the web type check.
- Not tried on a real call or in the desktop app; nothing here can run one. Encode quality and CPU load are unmeasured.

## Prior art

_not recorded_
