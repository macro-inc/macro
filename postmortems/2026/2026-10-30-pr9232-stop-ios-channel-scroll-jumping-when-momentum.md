---
pr: 9232
title: "fix(channels): stop iOS channel scroll jumping when momentum settles"
date: 2026-10-30
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Channel/ThreadList.tsx"
  - "apps/web/src/features/channel/Channel/create-scroll-compensation.ts"
  - "apps/web/src/features/channel/Channel/tests/create-scroll-compensation.test.ts"
  - "apps/web/src/features/channel/docs/sticky-scrolling.md"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: enriched
---

# fix(channels): stop iOS channel scroll jumping when momentum settles

[#9232](https://github.com/macro-inc/macro/pull/9232), merged 2026-10-30.

## Symptom

Scrolling up through a long channel on iOS could jump when momentum settled.

## Root cause

The delayed scroll compensation could write `scrollTop` while native momentum still moved the viewport. WebKit ignored the write and reported the original native position.

## Fix

`create-scroll-compensation.ts` waits for the native offset to settle before committing the adjustment. `ThreadList.tsx` distinguishes programmatic scroll events from native gesture activity.

## How it was found

Native app instrumentation captured offsets and compensation timing during the jumping scroll.

## Prevention

`apps/web/src/features/channel/Channel/tests/create-scroll-compensation.test.ts` covers settling before compensation, and `docs/agent-guide/channels.md` adds a manual momentum check.

## Prior art

- [#6338](https://github.com/macro-inc/macro/pull/6338): previously changed virtual scrolling for Safari and iOS.
