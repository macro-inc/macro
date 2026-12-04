---
pr: 5284
title: "fix(ios): share target drawer height"
date: 2026-07-29
area: "ios"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Call/call-events.ts"
  - "apps/web/src/features/channel/Call/tests/call-events.test.ts"
  - "apps/web/src/features/sharing/ios-share-sheet/IosShareSheet.tsx"
  - "apps/web/src/lib/service-clients/service-connection/websocket-payload.ts"
  - "apps/web/src/lib/service-clients/service-connection/websocket.ts"
severity: user-facing
source: enriched
---

# fix(ios): share target drawer height

[#5284](https://github.com/macro-inc/macro/pull/5284), merged 2026-07-29.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Set `targetHeight={80}` on the drawer in `IosShareSheet.tsx`. Move WebSocket payload parsing into `websocket-payload.ts` and keep the original module's re-export.

## How it was found

_not recorded_

## Prevention

Update `apps/web/src/features/channel/Call/tests/call-events.test.ts` to mock the WebSocket effect.

## Prior art

None found.
