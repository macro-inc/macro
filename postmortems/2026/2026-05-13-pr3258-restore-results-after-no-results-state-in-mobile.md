---
pr: 3258
title: "fix(mentions): restore results after no-results state in mobile mentions menu"
date: 2026-05-13
area: "mentions"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.tsx"
severity: user-facing
source: backfilled
---

# fix(mentions): restore results after no-results state in mobile mentions menu

[#3258](https://github.com/macro-inc/macro/pull/3258), merged 2026-05-13.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Restructures the mentions menu JSX so `VirtualizedItemList` stays mounted in view-all mode and "No results" is rendered alongside it when items are empty. Previously the list unmounted on empty results; on remount, an async re-computation of items could fire before layout settled, leaving the virtualizer's observers tracking an `offsetHeight=0` element and never recovering. This manifested on mobile (which is always in view-all mode) where backspacing from `@petx` to `@pet` left the menu blank.

  Before — outer Show on items.length, inner on viewAllMode:
```
  <Show when={items.length > 0} fallback={<NoResults/>}>
    <Show when={viewAllMode()} fallback={<BucketsView/>}>
      <Header/>
      <VirtualizedItemList items={...}/>
    </Show>
  </Show>
```
  When items.length hit 0, the outer Show swapped to "No results" → the entire inner subtree (including VirtualizedItemList) unmounted.

  After — outer Show on viewAllMode, inner on items.length only in the buckets branch:
```
  <Show when={viewAllMode()} fallback={
    <Show when={items.length > 0} fallback={<NoResults/>}>
      <BucketsView/>
    </Show>
  }>
    <Header/>
    <Show when={items.length === 0}><NoResults/></Show>
    <VirtualizedItemList items={...}/>
  </Show>
```
  In view-all mode (which mobile is always in), VirtualizedItemList is always mounted. "No results" is rendered alongside it as a sibling when the list is
  empty. The virtualizer never gets torn down, so it never gets into the bad state on remount.

  The non-view-all path (desktop buckets view) is unchanged — it still unmounts and shows "No results" when items are empty, which is fine there because no
  virtualizer is involved.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
