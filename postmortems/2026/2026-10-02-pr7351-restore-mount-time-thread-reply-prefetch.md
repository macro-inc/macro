---
pr: 7351
title: "fix(channel): restore mount-time thread reply prefetch"
date: 2026-10-02
area: "channel"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Thread/ChannelThread.tsx"
  - "apps/web/src/features/channel/Thread/create-thread-replies-fetch-gate.ts"
  - "apps/web/src/features/channel/Thread/tests/create-thread-replies-fetch-gate.test.ts"
severity: user-facing
source: enriched
---

# fix(channel): restore mount-time thread reply prefetch

[#7351](https://github.com/macro-inc/macro/pull/7351), merged 2026-10-02.

## Symptom

Expanding a long collapsed channel thread waited for a debounced request before showing its full replies.

## Root cause

`createThreadRepliesFetchGate` no longer used the reply count to start prefetching while the collapsed row was mounted.

## Fix

Pass the reply count from `ChannelThread.tsx` and restore mount prefetch above the visible reply threshold. Preserve debounce and immediate Find targeting.

## How it was found

A local eight-reply thread showed a request about 305 ms after expand before the fix.

## Prevention

Updated mount/expand debounce, immediate targeting, and unmount cancellation coverage in `Thread/tests/create-thread-replies-fetch-gate.test.ts`.

## Prior art

- [#7189](https://github.com/macro-inc/macro/pull/7189): Removed the mount-time reply count gate.\n- [#5040](https://github.com/macro-inc/macro/pull/5040): Restored debounce for the same fetch path.
