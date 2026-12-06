---
pr: 0
title: "fix(channels): hold a short channel's messages in place when its created line arrives"
date: 2026-12-06
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Channel/ThreadList.tsx"
  - "apps/web/src/features/channel/browser-test/thread-list-growth.browser.e2e.ts"
  - "apps/web/src/features/channel/browser-test/thread-list-growth.html"
  - "apps/web/src/features/channel/browser-test/thread-list-growth.tsx"
severity: user-facing
source: written
---

# fix(channels): hold a short channel's messages in place when its created line arrives

[#0](https://github.com/macro-inc/macro/pull/0), merged YYYY-MM-DD.

## Symptom

In a channel short enough to sit at the bottom of its pane, the messages
dropped for one frame when the "Channel … created" line appeared above them,
and the message under a still pointer lost its hover toolbar. The channels e2e
test THR-06 timed out clicking a reaction on a reply whose toolbar it had just
seen, on main on 2026-12-04 and again on 2026-12-06.

## Root cause

`ThreadList` placed each row of a short, end-aligned list by its top edge,
`translateY(item.start + shortListOffset)`, and the offset changes only once
the row is measured again. `ThreadRow` draws the created line inside the first
row, and only once the channel's record loads; on a fresh page that is after
the messages, since the channel directory's first read is discarded when the
cache's access policy changes at boot. Until the measurement landed, the first
row grew downward and pushed every message below it down. Chromium updated
hover against that frame, so the hovered message got `pointerleave` and its
toolbar, which is mounted only while the message is hovered or focused,
unmounted. Once the list settled, the pointer sat where the toolbar had been,
over the message above, and the toolbar never came back.

## Fix

A short, end-aligned list places each row by its bottom edge, at the place its
top edge gave it (`bottom: calc(100% - (shortListOffset + item.end))`). A row
that grows before it is measured now grows upward, which is where the
measurement puts it, so nothing below it moves. Lists taller than the pane
keep their top-edge placement.

## How it was found

Two THR-06 failures on main. Growing a block in the first row under a still
pointer on the full local stack lost the reply's toolbar in 8 of 8 runs before
the fix and none after.

## Prevention

`src/features/channel/browser-test/thread-list-growth.browser.e2e.ts` renders
the real `ThreadList` and message `Root`, points at a message's toolbar, grows
the first row, once keeping the list short and once making it taller than its
pane, and requires the message not to move and the toolbar to stay clickable.
Both cases fail against the old `ThreadList`. The channel browser suite runs
by hand; THR-06 in the channels e2e suite covers the whole app on main.

## Prior art

- [#4958](https://github.com/macro-inc/macro/pull/4958) `postmortems/2026/2026-07-17-pr4958-open-threads-at-the-bottom-without-jank.md`: `ThreadList` painted a position before measurement corrected it; the same one-frame gap, there at mount, here when a row grows.
- [#12484](https://github.com/macro-inc/macro/pull/12484) `postmortems/2026/2026-11-30-pr12484-keep-the-channel-header-and-created-row-while-the.md`: the created row depends on the channel directory, which restarts when the cache changes; that is why the line can arrive after the messages.
