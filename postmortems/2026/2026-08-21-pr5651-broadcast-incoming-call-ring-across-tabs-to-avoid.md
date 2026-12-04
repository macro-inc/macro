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
source: backfilled
---

# fix(calls): broadcast incoming-call ring across tabs to avoid duplicate ringers

[#5651](https://github.com/macro-inc/macro/pull/5651), merged 2026-08-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Call/tests/ring-coordination.test.ts`
- `apps/web/src/lib/core/cross-tab/tests/cross-tab-bus.test.ts`

## Prior art

_not recorded_
