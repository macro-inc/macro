---
pr: 11857
title: "fix(kanban): size board lanes from their rendered width"
date: 2026-11-23
area: "kanban"
crates:
  - "web"
paths:
  - "apps/web/src/components/kanban/kanban-board.tsx"
  - "apps/web/src/components/kanban/kanban-virtualizer.ts"
  - "apps/web/src/features/crm/browser-test/board.browser.e2e.ts"
  - "apps/web/src/features/crm/browser-test/board.tsx"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: backfilled
---

# fix(kanban): size board lanes from their rendered width

[#11857](https://github.com/macro-inc/macro/pull/11857), merged 2026-11-23.

## Symptom

_not recorded_

## Root cause

Board lanes are `w-84` (21rem), but the column virtualizer placed each lane in a fixed 336px slot, which matches 21rem only at a 16px root font size. With a larger root font (a larger browser default font size, or iOS Dynamic Type, which is 17px at its default), each lane is wider than its slot: the next lane is drawn over the right edge of its cards, and the scroll width, summed from the slots, ends before the last lane does. At a 20px root the lanes overlap by 68px; in the iOS apps at the default text size they overlap by 5px.

## Fix

```
before (20px root)   slot 336 | slot 336 | slot 336      lanes 420 wide, 352 apart -> overlap
after                slot 420 | slot 420 | slot 420      every slot as wide as a measured lane
```

One ResizeObserver watches the viewport and each mounted slot (which now carries `w-84`) and reports the lane width, including a change of less than a pixel. The virtualizer's size estimate is that width, so lanes that never mounted are placed and counted in the scroll width correctly, and a jump to the end lands on the real end.

When the width changes while the board is open (the text size changed), every lane moves but the viewport keeps its pixel offset. The board keeps the lane at the left edge where it was, keeps the end in view when it was scrolled to the end, and keeps the control holding focus in view (its start, when it is wider than the board) when its lane was in view. Both are judged against the viewport width from before the layout, which may narrow in the same layout. It sets the virtualizer's offset before re-measuring, so the lanes in view stay mounted and keep focus and unsaved input, and then dispatches a scroll event: the virtualizer reports the end of a scroll 150ms after the last one with the offset that scroll read, and a report still pending when the text size changed would otherwise put the old offset back and unmount the lanes in view.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/crm/browser-test/board.browser.e2e.ts`
- `apps/web/src/features/crm/browser-test/board.tsx`

## Prior art

_not recorded_
