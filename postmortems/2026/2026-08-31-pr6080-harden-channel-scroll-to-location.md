---
pr: 6080
title: "fix(channel): harden channel scroll to location"
date: 2026-08-31
area: "channel"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Channel/Channel.tsx"
  - "apps/web/src/features/channel/Channel/ThreadList.tsx"
  - "apps/web/src/features/channel/Channel/create-target-message-controller.ts"
  - "apps/web/src/features/channel/Channel/tests/create-target-message-controller.test.ts"
  - "apps/web/src/features/channel/Thread/create-target-reply-scroller.ts"
  - "apps/web/src/features/channel/Thread/tests/create-target-reply-scroller.test.ts"
  - "apps/web/src/features/channel/touch-drag.ts"
severity: user-facing
source: enriched
---

# fix(channel): harden channel scroll to location

[#6080](https://github.com/macro-inc/macro/pull/6080), merged 2026-08-31.

## Symptom

Navigating to a channel message or reply could scroll to the wrong location.

## Root cause

`Channel.tsx` used different pending-target checks to load thread data and suppress initial list scrolling. The initial-scroll check omitted pending reply targets.

## Fix

Use `hasPendingElementScroll()` for both checks in `Channel.tsx`. Coordinate the target controller, reply scroller, and thread list so pending element navigation can complete before the list's initial scroll.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#4993](https://github.com/macro-inc/macro/pull/4993): addressed scrolling to replies in nested channel threads.
