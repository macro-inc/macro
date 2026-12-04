---
pr: 13631
title: "fix(drive): let the touch Drive views scroll"
date: 2026-12-04
area: "drive"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/drive-view/AGENTS.md"
  - "apps/web/src/features/drive-view/browser-test/drive-mobile-scroll.browser.e2e.ts"
  - "apps/web/src/features/drive-view/browser-test/drive-redesign.tsx"
  - "apps/web/src/features/drive-view/browser-test/playwright.config.ts"
  - "apps/web/src/features/drive-view/views/mobile/drive-redesign-mobile.tsx"
  - "docs/agent-guide/files.md"
severity: user-facing
source: written
---

# fix(drive): let the touch Drive views scroll

[#13631](https://github.com/macro-inc/macro/pull/13631), not merged yet.

## Symptom

On a phone, the redesigned Drive's lists did not scroll: My Drive (List and
Grid), Recent, Shared with me, Starred, Trash, an open folder and search
results stopped at the bottom of the screen, and the items below it could not
be reached.

## Root cause

Each touch list is a `min-h-0 flex-1 overflow-y-auto` scroller placed directly
in `ViewShell.Content`, which is a block box (`min-h-0 min-w-0 flex-1`, no
`flex`). `flex-1` means nothing in a block box, so each scroller grew to its
content's height (about 4,000px for a long list), never overflowed, and the
collection frame's `overflow-hidden` clipped the rest. The touch workspace has
had this shape since it was added in #12143. The desktop workspace wraps its
content in a `size-full` flex box and was not affected.

## Fix

`ViewShell.Content` in `drive-redesign-mobile.tsx` takes `class="flex flex-col"`,
as the Tasks view's does, so its scroller children fill the frame and
scroll. Empty states, which are already `flex-1 justify-center`, now center in
the frame instead of sitting at its top.

## How it was found

A user report that the new Drive views don't scroll on mobile, then measuring
the scroller and its ancestors at 390x844 in Chromium and WebKit.

## Prevention

`drive-mobile-scroll.browser.e2e.ts` scrolls every touch Drive view and the
sidebar sheet at 390x844, by a touch drag in Chromium and by the wheel in
WebKit after checking that nothing cancels a touch drag, and expects the list
to move and its last item to come on screen. It fails on eight views, in both
engines, without the fix. The drive-view `AGENTS.md` notes that
`ViewShell.Content` is a block box.

## Prior art

None found. Searched postmortems and merged fix PRs for ViewShell.Content,
CollectionPanes, mobile/touch list scrolling and flex-1 scrollers; earlier
mobile scroll fixes (such as #3662) added a missing scroller rather than a
missing flex parent.
