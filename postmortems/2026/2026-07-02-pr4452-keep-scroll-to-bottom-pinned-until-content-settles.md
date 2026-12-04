---
pr: 4452
title: "fix(channel): keep scroll-to-bottom pinned until content settles"
date: 2026-07-02
area: "channel"
crates: []
paths:
  - "js/app/packages/channel/Channel/ThreadList.tsx"
severity: user-facing
source: enriched
---

# fix(channel): keep scroll-to-bottom pinned until content settles

[#4452](https://github.com/macro-inc/macro/pull/4452), merged 2026-07-02.

## Symptom

Scroll to Bottom could leave the latest channel message partly below the viewport if it grew after scrolling.

## Root cause

The virtual list stopped adjusting after its measurement settle window, and the scroller disabled browser anchoring. Later media or reply UI could extend the scroll range.

## Fix

`ThreadList.tsx` starts a bounded one-second re-pin after imperative bottom scrolling. It follows the true bottom during that interval and yields to user scrolling.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#2452](https://github.com/macro-inc/macro/pull/2452): Earlier channel scrolling fix for the iOS input focus path also covered by this change.
