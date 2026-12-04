---
pr: 6950
title: "fix(splits): keep the clicked link in view when it opens a new split"
date: 2026-09-24
area: "splits"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/components/SplitPanel.tsx"
  - "apps/web/src/components/app/split-layout/context.ts"
  - "apps/web/src/components/app/split-layout/layout.ts"
  - "apps/web/src/features/block-md/component/Notebook.tsx"
  - "apps/web/src/features/block-md/component/scrollAnchor.test.ts"
  - "apps/web/src/features/block-md/component/scrollAnchor.ts"
  - "apps/web/src/lib/core/util/scrollAnchor.test.ts"
  - "apps/web/src/lib/core/util/scrollAnchor.ts"
severity: user-facing
source: backfilled
---

# fix(splits): keep the clicked link in view when it opens a new split

[#6950](https://github.com/macro-inc/macro/pull/6950), merged 2026-09-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Clicking a mention that opens a new split used to scroll the clicked link out of view in the split it came from. Going from two splits to three narrows every panel. The text reflows while `scrollTop` stays the same, and native scroll anchoring keeps the text at the top of the viewport in place, so anything lower down (usually the link) gets pushed below the fold. On dev, a mention at y=941 ended up at y=1373, below a viewport that ends at 993. The same happened in a channel (855 → 1335).

**Approach**

- `SplitPanel` records the element last pressed inside it (a capture-phase `pointerdown`) and exposes it on the split panel context as `pointerTarget`.
- `useSplitLayout().openWithSplit` records that element's on-screen position before it opens anything. It does this only when a new split is requested. If the result is a new split, it holds the element at that position while the source split re-lays out.
- `holdScrollAnchor` restores the position right away and again on every resize of the scroller and its content, because the reflow comes in several passes: the panel width changes first, then components like the Drive sidebar or the md comment layout adjust in their own ResizeObservers. During the hold, native scroll anchoring is turned off so it can't pull the page back toward a different anchor. The hold ends after 1s or on any wheel, touch, pointer or key input on the scroller.

The anchor is whatever element was clicked, not something mention-specific. So this covers any link in any split that opens a new split: docs, channel messages, emails. It only acts when that element is on screen in its scroll container at click time. Keyboard opens and anything triggered outside a split don't change.

**Architectural change**

`features/block-md/component/scrollAnchor.ts` (the reading-position anchor from #6867) moves to `lib/core/util/scrollAnchor.ts`, so the split layout can reuse `ScrollAnchor` and `restoreScrollAnchor` without importing from the md feature. The new element anchor and the hold live next to it. `Notebook` only changes its import.

**Left out**

Only the split the click came from is held. The other splits also narrow, and they keep today's behavior: native scroll anchoring, which keeps the top of their viewport roughly in place.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-md/component/scrollAnchor.test.ts`
- `apps/web/src/lib/core/util/scrollAnchor.test.ts`

## Prior art

_not recorded_
