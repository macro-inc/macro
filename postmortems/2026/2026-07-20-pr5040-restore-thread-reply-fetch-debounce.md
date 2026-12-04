---
pr: 5040
title: "fix(channel): restore thread reply fetch debounce"
date: 2026-07-20
area: "channel"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Channel/Channel.tsx"
  - "apps/web/src/features/channel/Thread/ChannelThread.tsx"
  - "apps/web/src/features/channel/Thread/create-thread-replies-fetch-gate.ts"
  - "apps/web/src/features/channel/Thread/tests/create-thread-replies-fetch-gate.test.ts"
  - "apps/web/src/features/channel/Thread/types.ts"
  - "apps/web/src/lib/core/util/debounce.ts"
severity: user-facing
source: backfilled
---

# fix(channel): restore thread reply fetch debounce

[#5040](https://github.com/macro-inc/macro/pull/5040), merged 2026-07-20.

## Symptom

_not recorded_

## Root cause

[PR #3305](https://github.com/macro-inc/macro/pull/3305) unintentionally removed the existing reply-fetch debounce while optimizing in-channel search. That allowed transiently mounted virtualized threads to enable reply queries immediately. Normal expansion and non-search deep-link navigation are now debounced; Cmd+F retains immediate targeted-reply navigation.

## Fix

- Restore a 300 ms cold-start debounce before channel thread reply queries become enabled.
- Keep the immediate path only for the currently targeted reply while the channel Cmd+F find bar is open.
- Cancel pending debounce timers when transiently mounted threads unmount.

## How it was found

_not recorded_

## Prevention

- `bunx vitest run src/features/channel/Thread/tests` — 27 tests passed
- `bun run check` — type-check and Biome passed

## Prior art

_not recorded_
