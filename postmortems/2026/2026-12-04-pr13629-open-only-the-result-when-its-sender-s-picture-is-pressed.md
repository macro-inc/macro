---
pr: 13629
title: "fix(search): open only the result when its sender's picture is pressed"
date: 2026-12-04
area: "search"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/search.mdx"
  - "apps/web/src/features/entity/browser-test/search-snippet.browser.e2e.ts"
  - "apps/web/src/features/entity/browser-test/search-snippet.tsx"
  - "apps/web/src/features/entity/composed/list-entity/call.tsx"
  - "apps/web/src/features/entity/composed/list-entity/channel.tsx"
  - "apps/web/src/features/entity/extractors-search/search-content-hit-row.tsx"
  - "docs/agent-guide/search.md"
  - "postmortems/2026/2026-12-04-pr13629-open-only-the-result-when-its-sender-s-picture-is-pressed.md"
severity: user-facing
source: written
---

# fix(search): open only the result when its sender's picture is pressed

[#13629](https://github.com/macro-inc/macro/pull/13629), merged 2026-12-04.

## Symptom

In Search on a computer, a press on the sender's picture in a channel-message result opened the result and also a direct message with that person. With Shift, the DM opened beside Search. Call-recording rows did the same with the speaker's picture, and so did the sender's picture on the matching passages under **Show N matches**.

## Root cause

`UserIcon` opens a DM on mousedown unless it gets `suppressClick` or the device is touch, and since #6462 Shift sends that DM to a new split. The channel-message and call rows, and the matching passage under a result (`SearchContentHitRow`), rendered the author's `UserIcon` without `suppressClick`. So the picture's mousedown opened the DM, and the click then bubbled to the row, which opened the result. The email and calendar rows already pass `suppressClick` for this reason.

## Fix

The author's picture in the channel-message rows (single-line, narrow, wide), the call rows (narrow, wide) and the matching passages passes `suppressClick`, so a press is the row's press. The hover card still offers **DM**, and touch still opens the person's card. The participants tooltip on call rows keeps its own DM press.

## How it was found

Reported against Search, then reproduced on dev: a Shift-click on a message author's picture left the channel and an empty DM with the author beside Search. A plain click opened both, and the channel ended on top.

## Prevention

The search snippet fixture signs a viewer in and lists a DM with the author, so a press on the picture reaches the real DM path. The browser tests in `search-snippet.browser.e2e.ts` press and Shift-click the picture in each author row and in a speaker's passage, and expect only the result to open. Without the fix, all ten fail with the DM among the opened items.

## Prior art

- [#6462](https://github.com/macro-inc/macro/pull/6462) `postmortems/2026/2026-09-16-pr6462-make-shift-click-always-open-in-new-split-if.md`: it gave the avatar's DM press Shift-to-split, which turned the double open into a DM beside Search.
- [#5994](https://github.com/macro-inc/macro/pull/5994): the calendar result row's organizer picture passes `suppressClick`; this fix follows it.
- [#9341](https://github.com/macro-inc/macro/pull/9341) `postmortems/2026/2026-11-05-pr9341-create-dms-on-the-first-message-not-when-opening.md`: opening a person's DM doesn't create it, so the stray DMs stayed empty and left nothing behind.
