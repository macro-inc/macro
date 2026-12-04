---
pr: 5930
title: "fix(md-tables): require a long press before touch cell selection"
date: 2026-09-02
area: "md-tables"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/tables/tablePlugin.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/tables/tableTouchDragGuard.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/tables/tableTouchSelection.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/plugins/tables/tableTouchSelection.ts"
severity: user-facing
source: backfilled
---

# fix(md-tables): require a long press before touch cell selection

[#5930](https://github.com/macro-inc/macro/pull/5930), merged 2026-09-02.

## Symptom

Scrolling a document past a table on a phone selects cells. Touch a cell, drag, and every cell the finger crosses lights up — no pause required, and the selection stays after the finger lifts.

The intended gesture already exists in `tableTouchSelection`: press and hold ~400ms, the cell lights up, and only then does a drag extend the selection. It was never the only path to a selection.

`@lexical/table`'s `registerTableSelectionObserver` installs a window-level `pointerdown` handler that starts a drag selection for **any** pointer type. It sets the anchor cell on pointerdown and, from the first `pointermove`, turns the crossed cell into a focus cell. Its one touch guard (`if (event.pointerType !== 'touch')` around the anchor assignment) is defeated two lines later by `createPointerHandlers`, which sets the anchor anyway "to handle direct drag without clicking first". Its move handler gates on `(event.buttons & 1) === 1`, and a finger in contact with the screen reports the primary button as pressed, so a pan over a table is indistinguishable from a mouse drag as far as that handler is concerned.

The comment in `tableTouchSelection` assumed the browser claimed the touch drag for scrolling before those handlers saw movement. It does not: the pointermoves fire, the selection is made, and it survives the pan.

## Root cause

_not recorded_

## Fix

`tableTouchDragGuard` keeps touch `pointermove` from reaching that window-level handler for the whole gesture, leaving the long-press gesture as the only way a touch selects cells. It stops propagation on the document, which leaves other document-level listeners (the cell resizer, the long-press gesture itself) intact and only cuts off the window listeners further up the path. Mouse and pen are untouched, so desktop drag-to-select still works.

The guard is registered by `tablePlugin` rather than by the touch-selection plugin, for two reasons:

- The channel, comment, and chat editors register `tablePlugin` but not the touch gesture, so touch could only ever select cells there by accident.
- In read-only documents the touch gesture bails out on `editor.isEditable()` while the upstream handler kept running.

The redundant `stopPropagation()` inside the long-press move handler is removed now that the guard covers the whole gesture.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/core/component/LexicalMarkdown/plugins/tables/tableTouchSelection.test.ts`

The existing suite modelled touch `pointermove` with `buttons: 0` and a `document` target, which is not what a device sends — that is why it passed while the bug shipped. The helper now sets `buttons: 1` on moves and the drag tests dispatch from the pressed cell, matching how touch pointer events are targeted.

Added:

- `scrolls instead of selecting when the drag starts before the long press` — a finger that pans across three cells selects nothing, during or after the gesture.
- `leaves the caret alone when a table is only scrolled past` — same guarantee in an editor that never registers the touch gesture.
- `still lets a mouse drag select cells` — pins the desktop path the guard must not break.

All three fail without the guard; the mouse test passes both ways. The seven table suites pass (48 tests), and the full `apps/web` suite passed when this was verified together with #5946 (357 files, 3416 tests).

## Prior art

_not recorded_
