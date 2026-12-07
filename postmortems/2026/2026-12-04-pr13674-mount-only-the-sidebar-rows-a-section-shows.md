---
pr: 13674
title: "fix(channels): mount only the sidebar rows a section shows when Chat opens"
date: 2026-12-04
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channels-view/AGENTS.md"
  - "apps/web/src/features/channels-view/components/rail/next/ChannelRailVirtualizer.test.ts"
  - "apps/web/src/features/channels-view/components/rail/next/ChannelRailVirtualizer.tsx"
  - "apps/web/src/features/channels-view/components/rail/next/browser-test/playwright.config.ts"
  - "apps/web/src/features/channels-view/components/rail/next/browser-test/section-rows.browser.e2e.ts"
  - "apps/web/src/features/channels-view/components/rail/next/browser-test/section-rows.html"
  - "apps/web/src/features/channels-view/components/rail/next/browser-test/section-rows.tsx"
  - "apps/web/src/features/channels-view/components/rail/next/ExpandedChannelsRail.tsx"
  - "apps/web/src/features/channels-view/components/rail/next/section-rows-scroll.ts"
  - "postmortems/2026/2026-12-04-pr13674-mount-only-the-sidebar-rows-a-section-shows.md"
severity: user-facing
source: written
---

# fix(channels): mount only the sidebar rows a section shows when Chat opens

[#13674](https://github.com/macro-inc/macro/pull/13674).

## Symptom

Opening Chat, most noticeably in a new split, took longer than opening Mail or
Drive. With the redesigned sidebar (sections) on, every section below the fold
mounted a screenful of channel rows and dropped all but a few of them a frame
later: about 75 rows were created for the 39 that stay.

## Root cause

A section's rows scroll in the sidebar's own scroll root, offset by where the
section starts in it (`scrollMargin`). `BrowseSection` handed its rows that
scroll root at once but read the start on the next animation frame, so the
rows mounted as if the section sat at the top of the sidebar. Until its rows
mounted, a section was also measured as its heading alone, which moved every
section below it, so their starts were read wrong again for another frame.
Reading the start as the section mounts is still too early: during that update
the sidebar places each section at an estimated start, and moves it only once
it has measured the sections above.

## Fix

`createSectionRowsScroll` gives a section's rows no scroll root until it has
read the section's start, which it does as soon as the update that put the
section in the document has finished (a microtask later, before the frame is
drawn). While its rows have no scroll root, `ChannelRailVirtualizer` holds the
height they will start at (their count times the row estimate), so a section is
first measured at about its real size and the sections below it land where they
stay. A section closed and opened again (a new viewport), a new rail root, or
rows the section scrolled itself in the meantime wait for a new first read, and
a viewport out of the document has no start; the helper keeps this as a small
state machine. Opening Chat on the seeded account now creates the 39 rows that
stay and no others.

## How it was found

A report that Chat opened slowly in a new split. Production view traces put the
time in the click itself rather than in loading; local measurement on a seeded
account with about 970 channels counted the rows created during the open, and
a CPU profile put most of the click's time in mounting rows.

## Prevention

`ChannelRailVirtualizer.test.ts` mounts a section below the fold through the
real virtualizer and checks only the rows its start shows are created (it
fails with the start read a frame late), and that a reopened section and one
the rail takes over scrolling read their start again before listing rows. The
backend-free browser test `browser-test/section-rows.browser.e2e.ts` lays out
a sidebar of four sections over the real virtualizer and section scroll, in
Chromium, and fails if a row is created and dropped during the open, or if a
section scrolled into view mounts other rows than those in view and their
overscan or draws one outside its slot. It fails with the start read a frame
late (37 extra rows), with the start read inside the mounting update (4),
without the held height (28), with the scroll root unpositioned, and with
rows not offset by the section's start.

## Prior art

- [#5039](https://github.com/macro-inc/macro/pull/5039) `postmortems/2026/2026-07-20-pr5039-estimate-virtual-height.md`: start from a realistic size estimate to limit over-mounting before measurement.
- [#5014](https://github.com/macro-inc/macro/pull/5014) `postmortems/2026/2026-07-20-pr5014-prevent-over-mounting-messages-remove-itemsize.md`: a flat size guess mounted too many rows; keep estimates separate from overscan.
- [#894](https://github.com/macro-inc/macro/pull/894) `postmortems/2026/2026-01-09-pr894-channel-freezing-when-too-many-messages.md`: seed the first virtual range with a meaningful size.
- [#10357](https://github.com/macro-inc/macro/pull/10357) `postmortems/2026/2026-11-12-pr10357-stop-sidebar-rows-from-stacking-after-a-navigation.md`: `ChannelRailVirtualizer` keeps a key's cached size when the measured row belongs to another key.
- [#9835](https://github.com/macro-inc/macro/pull/9835) `postmortems/2026/2026-11-05-pr9835-open-chat-sidebar-search-without-crashing-the-rail.md`: never read `outerScroll()` while a section's virtualizer tears down.
- [#7030](https://github.com/macro-inc/macro/pull/7030) `postmortems/2026/2026-09-25-pr7030-don-t-grow-the-composer-from-zero-after-an.md`: keep the initial layout until the first valid measurement.

Pattern: a size guessed too small, or a measurement taken before the content is in place, distorts the first virtual range until a later measurement corrects it.
