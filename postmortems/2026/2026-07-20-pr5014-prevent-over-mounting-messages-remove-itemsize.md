---
pr: 5014
title: "fix(channels): prevent over mounting messages (remove itemSize guess)"
date: 2026-07-20
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Channel/ThreadList.tsx"
  - "apps/web/tests/e2e/helpers/scroll-presentation.ts"
  - "apps/web/tests/e2e/local-channel-scroll.spec.ts"
  - "tooling/seed_cli/seed/local_e2e/channel_messages.sql"
severity: user-facing
source: enriched
---

# fix(channels): prevent over mounting messages (remove itemSize guess)

[#5014](https://github.com/macro-inc/macro/pull/5014), merged 2026-07-20.

## Symptom

Opening a channel to a reply-heavy area could briefly mount far more messages than fit on screen.

## Root cause

`ThreadList.tsx` supplied a fixed 64-pixel item size to the virtual list, underestimating the height of threads with replies.

## Fix

Remove the fixed `itemSize` so the virtualizer can estimate from actual row measurements. Keep the 64-pixel buffer separate from item sizing.

## How it was found

A trace showed excessive mounts before the rows settled.

## Prevention

`apps/web/tests/e2e/local-channel-scroll.spec.ts` uses reply-heavy seeded rows and a mount observer to cap transient counts at eight threads and 32 messages.

## Prior art

- [#4958](https://github.com/macro-inc/macro/pull/4958): Addressed scrolling at the bottom of channel threads.
