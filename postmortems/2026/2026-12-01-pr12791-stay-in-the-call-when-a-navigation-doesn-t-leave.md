---
pr: 12791
title: "fix(calls): stay in the call when a navigation doesn't leave the page"
date: 2026-12-01
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Call/CallContext.tsx"
  - "apps/web/src/features/channel/Call/LivekitJsCallController.ts"
  - "apps/web/src/features/channel/Call/call-audio-receiver-stats.ts"
  - "apps/web/src/features/channel/Call/tests/call-audio-receiver-stats.test.ts"
  - "apps/web/src/features/channel/Call/tests/livekit-js-call-controller.test.ts"
  - "apps/web/src/lib/core/util/url.ts"
severity: user-facing
source: backfilled
---

# fix(calls): stay in the call when a navigation doesn't leave the page

[#12791](https://github.com/macro-inc/macro/pull/12791), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

Macro task: audio cuts in and out on Macro calls.

## Fix

Calls no longer end on `beforeunload` (LiveKit's `disconnectOnPageLeave` off; the controller disconnects on `pagehide`), so a navigation the page never completes keeps the call. A page leave is recorded as `call.connection.page_leave`, and the receiver audio summary (`statsVersion: 2`) rates only audible concealment over audible playout and reports real packet loss.

## How it was found

_not recorded_

## Prevention

- New controller tests: a `beforeunload` leaves the room connected, `pagehide` disconnects it, and a disposed controller stops listening; the Room is built with `disconnectOnPageLeave: false`.
- New receiver-stats test: a fully muted interval is not rated; 0.3 s of dropout in 3 s of speech after 27 s muted rates 10%, and 10% packet loss is reported.
- New controller assertion: `pagehide` records `call.connection.page_leave` with the call id.
- `vitest --project channel` on the Call tests (358 passing), `bun run type-check`, `just check`.
- Not run in a live call: the drop needs a real navigation the native layer cancels mid-call; the unit tests cover the handler that ended the call.

## Prior art

_not recorded_
