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
source: enriched
---

# fix(calls): stay in the call when a navigation doesn't leave the page

[#12791](https://github.com/macro-inc/macro/pull/12791), merged 2026-12-01.

## Symptom

An active call could disconnect during navigation even though the page stayed open. Call diagnostics also understated loss and included muted intervals in concealment.

## Root cause

LiveKit and the app listened for `beforeunload`, which can precede a cancelled navigation. Receiver stats read incomplete counters and treated muted intervals as speech.

## Fix

Disable LiveKit's automatic leave behavior and disconnect in `LivekitJsCallController.ts` on `pagehide`. Trace actual page leaves and improve loss and concealment measurements using receiver data and voiced intervals.

## How it was found

Production traces showed client-initiated drops without a leave or reload, followed by rejoins.

## Prevention

Add page-event and telemetry coverage in `features/channel/Call/tests/livekit-js-call-controller.test.ts` and audible interval coverage in `call-audio-receiver-stats.test.ts`.

## Prior art

None found.
