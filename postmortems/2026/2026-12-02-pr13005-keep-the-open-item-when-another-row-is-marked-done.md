---
pr: 13005
title: "fix(home): keep the open item when another row is marked done"
date: 2026-12-02
area: "home"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/home.mdx"
  - "apps/web/src/features/home/components/HomeList.tsx"
  - "apps/web/src/features/home/home-calendar-preview.ts"
  - "apps/web/src/features/home/home-open-row.test.ts"
  - "apps/web/src/features/home/home-open-row.ts"
  - "apps/web/src/features/home/home-view-context.tsx"
  - "apps/web/src/features/next-soup/actions/entity-action-context.ts"
  - "apps/web/src/features/next-soup/actions/make-create-reminder-action.test.ts"
  - "apps/web/src/features/next-soup/actions/make-create-reminder-action.ts"
  - "apps/web/src/features/next-soup/actions/make-mark-done-action.test.ts"
  - "apps/web/src/features/next-soup/actions/make-mark-done-action.ts"
  - "apps/web/src/features/next-soup/actions/open-entity.ts"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(home): keep the open item when another row is marked done

[#13005](https://github.com/macro-inc/macro/pull/13005), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

Home previews its focused row, but a row's right-click menu (and a touch swipe) moves focus onto the row it acts on. Mark done then treated that row as the one the list was on: it moved focus to the row after it, opened that row in the preview, cleared the selection, and its Undo opened the marked row. So with one item open, marking any other row done switched what you had open.

## Fix

- `EntityActionListState` gains an optional `openEntity` accessor: the entity the list shows open, while it shows one, and a way to focus its row again without scrolling. Lists without it, and Home while it shows no preview, behave as before.
- Mark done's `executeWithSoup`, and the advance after **Remind me**, ask `movesOnWithout` (new `next-soup/actions/open-entity.ts`) whether the done takes the open entity. On touch, where the marked rows fold first, the done asks once they have folded, so a row opened in the meantime counts; if nothing is open by then, it keeps the answer from when it began. If the done takes the open entity, it moves on exactly as before. If not, `stayOnOpenEntity` puts focus back on the open entity's row when an action had moved it onto a leaving row. It clears the selection only if the done took selected rows. The done then carries no focus restore or navigation for Undo, and its Undo doesn't hand the keyboard back to the list (`keepFocusOnUndo`).
- Home supplies the open entity through `createHomeOpenRow` (`features/home/home-open-row.ts`). It records each entity Home asks to preview (rows it opens, the item after a done, a session the composer starts) with the preview that entity opens: its block type and id, or its calendar event. The record counts only while Home shows that preview beside the list. Otherwise the focused row counts if it opens what's shown, then the one row that does. With none of those, actions move on from focus as before. That covers a preview the host refused because the item is open in another split, split Back, and a preview restored with the page. While a keyboard move's delayed preview is due, actions also move on as before, and an action that moves the list's focus cancels that preview, so `e` pressed right after an arrow key still moves on and never opens the row it just marked. Before a menu or swipe moves focus, `focusActionRow` pins the open entity.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/home/home-open-row.test.ts`
- `apps/web/src/features/next-soup/actions/make-create-reminder-action.test.ts`
- `apps/web/src/features/next-soup/actions/make-mark-done-action.test.ts`

## Prior art

_not recorded_
