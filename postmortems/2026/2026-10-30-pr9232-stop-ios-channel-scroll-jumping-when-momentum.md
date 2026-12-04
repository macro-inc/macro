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
source: backfilled
---

# fix(channels): stop iOS channel scroll jumping when momentum settles

[#9232](https://github.com/macro-inc/macro/pull/9232), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

Scrolling up through a long channel in the iOS app intermittently jumped by
hundreds or thousands of pixels.

On WebKit, the channel list (`ThreadList`) avoids writing `scrollTop` during
a gesture, because a write interrupts native momentum. Row resizes and
older-page prepends instead counter-shift the rows, and the accumulated
adjustment is committed to `scrollTop` once scrolling settles. On iOS that
commit sometimes landed while native scrolling was still moving. WebKit
drops a `scrollTop` write made during a user scroll: the next scroll event
reports the native position, and the list jumps by the whole adjustment.

Instrumenting the native app in the iOS Simulator (a long channel, the same
scripted fling sequence after a clean relaunch) showed three ways the commit
came too early:

- The 150ms idle timer counted only scroll events. A busy main thread
  (laying out new rows, prepending a page) delays scroll events while momentum
  keeps moving, so the timer fired mid-fling. Every commit made after
  `scrollTop` had moved past the last scroll event was dropped; every commit
  made with `scrollTop` at rest stuck.
- iOS sends no `touchstart` for a fling that begins during momentum
  (22 flings produced 12 `touchstart`s). Compensation stayed off for those
  flings, so corrections wrote `scrollTop` directly and were dropped too.
- Reaching a scroll boundary committed immediately, mid-bounce or while a
  finger held the list against the edge. One such write was dropped and
  jumped the list 24,531px to the start of loaded history.

Before: 2–3 dropped writes per run, about 9,000–11,000px of jumping, with the
same 8,989px jump at the same point in both baseline runs. After: none in four
runs.

## Fix

```
gesture or momentum ──▶ corrections counter-shift rows (adjustment += delta)
                                   │
            scroll event (not our own write) keeps compensation active
                                   │
       every 150ms: has scrollTop moved since the timer started? ── yes ──▶ wait again
                                   │ no, in bounds, no finger down
                                   ▼
            remove the shift and write scrollTop once (same task)
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Channel/tests/create-scroll-compensation.test.ts`

## Prior art

_not recorded_
