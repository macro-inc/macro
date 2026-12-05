---
pr: 12506
title: "fix(channels): keep messages whole in swipe rows when a phone turns"
date: 2026-12-04
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/AGENTS.md"
  - "apps/web/src/components/app/mobile/SwipableRow.tsx"
  - "apps/web/src/components/app/mobile/browser-test/playwright.config.ts"
  - "apps/web/src/components/app/mobile/browser-test/swipe-row-reflow.browser.e2e.ts"
  - "apps/web/src/components/app/mobile/browser-test/swipe-row-reflow.html"
  - "apps/web/src/components/app/mobile/browser-test/swipe-row-reflow.tsx"
  - "postmortems/2026/2026-12-04-pr12506-keep-messages-whole-in-swipe-rows-when-a-phone-turns.md"
severity: user-facing
source: written
---

# fix(channels): keep messages whole in swipe rows when a phone turns

[#12506](https://github.com/macro-inc/macro/pull/12506), opened 2026-11-30.

## Symptom

On an iPhone, multi-line channel messages lost their author and time line and
the top of their first line, and the longest also lost their last lines, after
the timeline narrowed in place (the phone turning from landscape to portrait).
One-line messages, dividers and the gaps between rows stayed whole. Chromium
at Android width and a narrow desktop split rendered the same messages whole.

## Root cause

On a touch device, a channel message that can be replied to sits in
`SwipableRow` under the timeline's row provider (swipe to reply, #4657). The
row is a one-column grid (`grid-rows-[1fr]`, `[0fr]` to fold) whose swipe
surface always had `min-h-0` (since #784). When the row narrowed, WebKit
kept that zero-minimum grid item at its old height instead of growing it to the
rewrapped message, and the centered, `overflow-hidden` content box cut the
message equally at the top and bottom. Chromium resizes the item.

## Fix

The surface gets `min-h-0` only while the row folds away or slides back open:
from the collapsing phase on, and while `expandRow` unfolds a kept row, until
the row's own `grid-template-rows` transition ends (with a timer as backstop).
An open row's surface keeps its content's height, so it grows with the message.

## How it was found

A user report with a phone screenshot. Recording frames of the real channel
timeline in WebKit at 390 and 430 px wide reproduced it; a build from before the
suspected recent PRs clipped the same rows by the same amounts.

## Prevention

`swipe-row-reflow.browser.e2e.ts` turns a phone holding swipe rows from
landscape to portrait and back in Chromium and WebKit (`phone-webkit`) and
expects no row to cut its message; in WebKit it fails on the old row (56 px and
12 px cut at top and bottom). It also checks that a fold, an unfold and a
repeated unfold slide rather than jump: not at the end right after the list
action, partway with the row's transition seeked halfway, and only at the end
once most of the transition has run.

## Prior art

- [#6315](https://github.com/macro-inc/macro/pull/6315) `postmortems/2026/2026-09-10-pr6315-stop-panel-header-growing-on-relayout-in-safari.md`: WebKit reuses a grid row's previous height on relayout; same engine behavior, a different element.
- [#11486](https://github.com/macro-inc/macro/pull/11486) `postmortems/2026/2026-11-20-pr11486-fold-done-rows-and-their-dividers-away-on-touch.md`: added `expandRow` for kept rows, whose unfold this fix now holds the zero minimum through.
