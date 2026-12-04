---
pr: 13056
title: "fix(mark-done): return the highlight to the row an Undo restores"
date: 2026-12-02
area: "mark-done"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/email-view-context.test.tsx"
  - "apps/web/src/features/email-view/email-view-context.tsx"
  - "apps/web/src/features/email-view/use-email-detail-list-navigation.test.ts"
  - "apps/web/src/features/email-view/use-email-detail-list-navigation.ts"
  - "apps/web/src/features/home/components/HomeList.tsx"
  - "apps/web/src/features/home/home-open-row.test.ts"
  - "apps/web/src/features/home/home-open-row.ts"
  - "apps/web/src/features/next-soup/actions/make-mark-done-action.pending.test.tsx"
  - "apps/web/src/features/next-soup/actions/make-mark-done-action.test.ts"
  - "apps/web/src/features/next-soup/actions/make-mark-done-action.ts"
  - "apps/web/src/features/next-soup/actions/open-entity.ts"
  - "apps/web/src/features/next-soup/actions/restore-row-focus.test.ts"
  - "apps/web/src/features/next-soup/actions/restore-row-focus.ts"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(mark-done): return the highlight to the row an Undo restores

[#13056](https://github.com/macro-inc/macro/pull/13056), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

Marking the open item done moves the list on to the next row. Undo brought the item back, and Home's preview returned to it, but the list's highlight (and with it the keyboard's place) stayed on the next row, so the next `e` or arrow acted from the wrong row. Mail did the same: after Undo, the cursor and the reading pane stayed on the next thread.

Undo set the list's focus on the restored row at once. The list shows that row again only after the done overlay's query observers hear of the Undo, which TanStack notifies on its next tick. Focus on a row the list doesn't have does nothing.

A done from Mail's open thread (its **Mark done**, or `e` in the thread) failed differently. Its Undo went back through the thread view's own list navigation. By then the reading pane had moved to the next thread and that view had been replaced, so the Undo moved neither the pane nor the highlight.

Separately, after a done that took another row, Home put the highlight back on its open row but left the Shift-selection starting point on the row just marked. Shift+arrow then extended from the wrong row; Mail's equivalent already moves the starting point.

## Fix

- `focusRestoredRow` (`next-soup/actions/restore-row-focus.ts`) takes a lookup for the restored row, the cursor and a focus setter. It focuses the row at once when it is listed. Otherwise it waits for it with `until` and `raceTimeout` from `@solid-primitives/promise`, for up to two seconds. A cursor moved during the wait stays where it was put.
- Mark done's move-on path uses it as the focus restore its Undo runs, on the entity and the delegated paths. It looks the row up by its key and then by its item, so a grouped row that comes back under another group is still found. Because it goes through the action state's `focus.set`, Mail's `onFocus` wiring makes the reading pane follow the restored thread, as it follows any action's cursor move.
- Mail's thread path (`use-email-detail-list-navigation.ts`) undoes through the Email view's `openThread` and list controller, which outlive the thread view. The restored thread reopens at once, with or without the reading pane. Once its row is listed, the cursor and the Shift-selection start go back on it, as the view's own sync (`selectedThread`) does for a thread whose row is listed when it opens. Beside the pane, the Undo also asks the pane to focus the restored thread (`requestFocus`), as opening a row in the pane does. So the keyboard goes back to where the done was made, as it does for a done from the list.
- The Email view's `openThread` refuses once the view has unmounted, and the Undo stops there. An Undo after the split has moved to another view leaves that view and its history alone.
- `focusRestoredRow` stops waiting as soon as the cursor moves, so a cursor moved away and back keeps its row.
- Home's work feed undoes through a delegate, which put the highlight and the preview back only once the Undo's write had landed. The wait for the row then started after any key pressed during the write, so the Undo took the cursor back from it. The delegated Undo now returns them as it is pressed, after showing rows a committed done hid, as the entity path does; the rows still come back when they did. Those rows come back only once the Undo's write settles, so the cursor's two-second wait for the row counts from then, and a slow write still finds it.
- `createHomeOpenRow` now refocuses Home's open row itself, from the row id, the list and a list-focus callback, and makes that row the Shift-selection anchor. It takes the same inputs as Mail's `createEmailOpenThread`, and `HomeList` passes them instead of its inline `focusEntityRow`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-view/email-view-context.test.tsx`
- `apps/web/src/features/email-view/use-email-detail-list-navigation.test.ts`
- `apps/web/src/features/home/home-open-row.test.ts`
- `apps/web/src/features/next-soup/actions/make-mark-done-action.pending.test.tsx`
- `apps/web/src/features/next-soup/actions/make-mark-done-action.test.ts`
- `apps/web/src/features/next-soup/actions/restore-row-focus.test.ts`

## Prior art

_not recorded_
