---
pr: 772
title: "fix(crm): focus the field when arrowing onto a table row below the view"
date: 2026-12-10
area: "crm"
crates:
  - "web"
paths:
  - "apps/web/src/features/database/components/database-table.tsx"
  - "apps/web/src/features/database/components/database-table.test.tsx"
  - "postmortems/2026/2026-12-10-pr772-focus-the-field-when-arrowing-onto-a-table-row-below-the-view.md"
severity: user-facing
source: written
---

# fix(crm): focus the field when arrowing onto a table row below the view

[#772](https://github.com/macro-inc/macro-internal/pull/772).

## Symptom

In a pipeline's table view, pressing Down from a focused cell onto a saved row just below the visible area focused the cell itself instead of its field. Typing a value or pressing Enter then did nothing. Moving up and back down, once the row had turned live, worked. Down onto the new-record row and Enter or Tab into the row below were not affected.

## Root cause

The table draws rows mounted out of view, or mid-scroll, as previews without field controls, and turns them live once scrolling settles and they are in view (#7539). `moveFocus` in `apps/web/src/features/database/components/database-table.tsx` handled two cases: a target cell that is not mounted, which it queues through `pendingFocus` / `pendingEdit` so `focusRequestedCell` / `editRequestedCell` upgrade the row and focus its field once it registers; and a mounted target cell, which it focuses directly through its registered control. A preview row's cell is mounted but has no control, so the second branch fell back to focusing the bare cell. Nothing upgraded the row: it sat just outside the virtualizer's visible range, and when native focus scrolled it in, the upgrade replaced the cell's contents without moving focus into the new field.

## Fix

`moveFocus` sends a move onto a row that is still a preview through the pending path, the same one used for an unmounted row. `focusRequestedCell` and `editRequestedCell` upgrade the preview row first, then focus or open its field; `revealRow` scrolls it into view.

## How it was found

A keyboard-driven dev walk of a pipeline table, while checking the board focus fix in #730.

## Prevention

A table test scrolls so the rows below mount as previews, arrows down from a live row onto a preview row, and checks that focus lands on the field and that typing opens its editor. It fails on the code before this fix. jsdom has no layout, so its preview row is one waiting out the upgrade delay inside the view; the scroll for a row below the view is checked in a browser.

## Prior art

- [#734](https://github.com/macro-inc/macro-internal/pull/734) `postmortems/2026/2026-12-10-pr734-stop-enter-into-a-preview-row-from-throwing-in-a-table.md`: Enter and Tab into a preview row; the edit path upgrades the row first and re-entry through `register()` has to be tolerated. This fix reuses that path rather than adding a second upgrade.
- [macro-inc/macro#7539](https://github.com/macro-inc/macro/pull/7539) (no postmortem): introduced preview rows and the upgrade at the top of `editRequestedCell`; `moveFocus` never got one.
- [macro-inc/macro#8153](https://github.com/macro-inc/macro/pull/8153) `postmortems/2026/2026-10-16-pr8153-polish-editing-and-keyboard-navigation.md`: the grid's focus and edit-request flow this fix routes through.
- [#646](https://github.com/macro-inc/macro-internal/pull/646) `postmortems/2026/2026-12-10-pr646-leave-focus-on-a-table-cell-after-discard-draft.md`: focusing a bare cell or grid element instead of a control dead-ends keyboard use; the same failure mode.
- [#635](https://github.com/macro-inc/macro-internal/pull/635) `postmortems/2026/2026-12-10-pr635-mark-saving-table-cells-and-refocus-a-failed-edit-s-cell.md`: focus lost when a control is replaced, with nothing putting it back.
