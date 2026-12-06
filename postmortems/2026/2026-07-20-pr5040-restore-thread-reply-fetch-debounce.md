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
source: enriched
---

# fix(channel): restore thread reply fetch debounce

[#5040](https://github.com/macro-inc/macro/pull/5040), merged 2026-07-20.

## Symptom

Briefly mounted virtual thread rows could trigger immediate reply requests.

## Root cause

`ChannelThread.tsx` enabled reply queries immediately for expanded threads, targeted replies, or threads over the visible-reply limit.

## Fix

`create-thread-replies-fetch-gate.ts` delays normal cold-start requests by 300 ms and keeps immediate fetching for the currently targeted reply while Find is open. `apps/web/src/lib/core/util/debounce.ts` cancels the pending gate timer on cleanup.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/channel/Thread/tests/create-thread-replies-fetch-gate.test.ts` covers delayed enabling, the targeted Find exception, and cleanup when transient rows unmount.

## Prior art

- [#3305](https://github.com/macro-inc/macro/pull/3305): Removed the original debounce during in-channel search work.
