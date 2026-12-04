---
pr: 5651
title: "fix(calls): broadcast incoming-call ring across tabs to avoid duplicate ringers"
date: 2026-08-21
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/package.json"
  - "apps/web/src/components/app/ReactiveFavicon.tsx"
  - "apps/web/src/features/auth/EmailAuth.tsx"
  - "apps/web/src/features/block-call/sidebar/active-call-widget.tsx"
  - "apps/web/src/features/block-call/sidebar/incoming-calls.ts"
  - "apps/web/src/features/channel/Call/CallStartedNotifier.tsx"
  - "apps/web/src/features/channel/Call/call-resolution.ts"
  - "apps/web/src/features/channel/Call/ring-coordination.ts"
  - "apps/web/src/features/channel/Call/tests/ring-coordination.test.ts"
  - "apps/web/src/features/notifications/components/PlatformNotificationProvider.tsx"
  - "apps/web/src/features/notifications/index.ts"
  - "apps/web/src/features/notifications/notification-election.ts"
  - "apps/web/src/lib/core/auth/channel.ts"
  - "apps/web/src/lib/core/auth/login-events.ts"
  - "apps/web/src/lib/core/cross-tab/cross-tab-bus.ts"
  - "apps/web/src/lib/core/cross-tab/tab-leader.ts"
  - "apps/web/src/lib/core/cross-tab/tests/cross-tab-bus.test.ts"
  - "apps/web/src/lib/core/util/evictOldest.ts"
  - "apps/web/src/lib/core/util/licenseUpdateBroadcastChannel.ts"
  - "apps/web/src/lib/queries/soup/backfill.ts"
  - "apps/web/src/lib/signals/broadcastChannels.ts"
  - "apps/web/src/routes/Root.tsx"
  - "bun.lock"
  - "nix-support/node_modules-hashes.json"
severity: user-facing
source: enriched
---

# fix(calls): broadcast incoming-call ring across tabs to avoid duplicate ringers

[#5651](https://github.com/macro-inc/macro/pull/5651), merged 2026-08-21.

## Symptom

An incoming call rang audibly in each open browser tab.

## Root cause

Each tab started its own audio from the call-start websocket event. Cross-tab notification leadership covered the toast but did not coordinate audio.

## Fix

`ring-coordination.ts` elects one audible tab per call and lets another tab take over when the winner's heartbeat expires. The app uses a shared cross-tab bus for messaging.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/channel/Call/tests/ring-coordination.test.ts` and `apps/web/src/lib/core/cross-tab/tests/cross-tab-bus.test.ts` add coverage for election and shared transport.

## Prior art

- [#5541](https://github.com/macro-inc/macro/pull/5541): Coordinated dismissal of answered calls across tabs.
