---
pr: 9345
title: "fix(channels): stop iOS channel scrolling at the latest message"
date: 2026-11-02
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Channel/ThreadList.tsx"
  - "apps/web/src/features/channel/Channel/tests/thread-list-pagination.test.tsx"
  - "apps/web/src/features/channel/docs/sticky-scrolling.md"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: backfilled
---

# fix(channels): stop iOS channel scrolling at the latest message

[#9345](https://github.com/macro-inc/macro/pull/9345), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

On iOS, flinging up into history in a channel opened for the first time and then
flinging back down scrolled past the latest message into blank space, a full
screen or more of nothing, until the gesture settled and the list snapped back.
In the simulator a channel with tall messages showed up to ~5,300px of blank
space below the last row.

While a touch or wheel gesture is active, WebKit compensation shifts the rows by
the pending adjustment instead of writing `scrollTop` (writes during momentum are
dropped). The sizer kept the full logical height, so a positive adjustment left
that many pixels of scrollable space past the last row. A cold channel has no
measured rows, so first measurements of tall messages above the viewport (plus
history prepended mid-gesture) build adjustments of several thousand pixels.
#9232 removed the edge release that used to commit the adjustment at the
bottom, which made the gap reachable.

## Fix

```
             before                          after
 rows      shifted up by adj               shifted up by adj
 sizer     total                           total - adj
 native    scrolls adj px past last row    stops at the last row
```

When compensation ends, the sizer returns to the full total before the logical
offset is written, so committing the adjustment still does not move the content.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Channel/tests/thread-list-pagination.test.tsx`

## Prior art

_not recorded_
