---
pr: 14497
title: "fix(channels): keep sidebar row sizes in step with rows resized during a transition"
date: 2026-12-07
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channels-view/AGENTS.md"
  - "apps/web/src/features/channels-view/browser-test/fixture.tsx"
  - "apps/web/src/features/channels-view/browser-test/index.html"
  - "apps/web/src/features/channels-view/browser-test/pending.browser.e2e.ts"
  - "apps/web/src/features/channels-view/browser-test/playwright.config.ts"
  - "apps/web/src/features/channels-view/browser-test/vite.config.ts"
  - "apps/web/src/features/channels-view/components/rail/next/ChannelRailVirtualizer.test.ts"
  - "apps/web/src/features/channels-view/components/rail/next/ChannelRailVirtualizer.tsx"
  - "postmortems/2026/2026-12-07-pr14497-keep-sidebar-row-sizes-measured-during-transitions.md"
severity: user-facing
source: written
---

# fix(channels): keep sidebar row sizes in step with rows resized during a transition

[#14497](https://github.com/macro-inc/macro/pull/14497).

## Symptom

In the sectioned Chat sidebar, rows were drawn on top of each other or over
the next section's heading, and stayed that way until the list was scrolled
far enough to remount them. It was reported again after #10357 had fixed a
similar overlap after navigations.

## Root cause

`ChannelRailVirtualizer` measures rows against the virtualizer's keys, which a
pending transition (a navigation waiting on its route) moves ahead of the rows
on screen. Two measurements went wrong in that window and were never redone:

- A ResizeObserver report for a row whose on-screen index is past the end of
  the pending keys is dropped by TanStack Virtual. After the transition
  commits, the row's index effect calls `measureElement` without an entry,
  which returns the cached size, so the old size stays. A section status row
  that grew while a row above it left kept size 0 and drew over the next
  section.
- When Solid redoes a transition it leaves rows it built and never attached.
  Their index effects still ran `measureElement` on the detached node, which
  read a height of 0 for new keys and made TanStack observe the detached node
  in place of the attached row with the same key, so that row's later resizes
  were never seen.

## Fix

A row is measured once it is attached rather than when its index is set, and
once a key change commits, every attached row that shows its own key is
observed again and re-read from the DOM when its cached size differs.

## How it was found

A user report with a screenshot. A Chromium fixture that drives the real
virtualizer through pending transitions, scrolling, and resizes reproduced
both paths; a random walk over those steps with size checks found the dropped
resize.

## Prevention

`ChannelRailVirtualizer.test.ts` covers a row resized while a transition
removes a row above it, and `channels-view/browser-test` checks row layout
after pending moves, adds, removals, scrolls, and status resizes in Chromium.

## Prior art

- [#10357](https://github.com/macro-inc/macro/pull/10357): kept a row's size
  when it was measured at an index the pending keys gave another key, but left
  resizes dropped during the transition and measurements of detached rows.
