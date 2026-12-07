---
pr: 14443
title: "fix(channels): keep find from scrolling back to its match when the channel updates"
date: 2026-12-07
area: "channels"
crates:
  - "web"
  - "docs"
paths:
  - "apps/docs/product/channels.mdx"
  - "apps/web/src/features/channel/Channel/browser-test/fixture.tsx"
  - "apps/web/src/features/channel/Channel/browser-test/thread-list.browser.e2e.ts"
  - "apps/web/src/features/channel/Channel/create-channel-find-bar.ts"
  - "apps/web/src/lib/core/component/createFindBarController.test.ts"
  - "apps/web/src/lib/core/component/createFindBarController.ts"
  - "docs/agent-guide/channels.md"
  - "postmortems/2026/2026-12-07-pr14443-keep-find-from-scrolling-back-to-its-match-when-the-channel-updates.md"
severity: user-facing
source: written
---

# fix(channels): keep find from scrolling back to its match when the channel updates

[#14443](https://github.com/macro-inc/macro/pull/14443), merged 2026-12-07.

## Symptom

With find open in a channel and a match selected, a person scrolled away, for example to the bottom. A few seconds later the list jumped back to the same match and flashed it again. The counter stayed on the same match and no key was pressed. It happened again with every live update in a busy channel, and when another channel was opened in a second split.

## Root cause

`createFindBarController` ran `source.navigate` for the current match on every change to `source.results`. Channel find's results are a list over `useSearchChannelQuery`, whose options include a channel-names memo built from the channel directory. A directory update (a new message, a channel opened and marked viewed) rebuilt the options with a new `select`. TanStack then re-selected the same cached pages into new objects, with no request and the same `dataUpdatedAt`, because solid-query turns structural sharing off. The new list re-ran the controller's effect, which navigated: scroll plus flash.

## Fix

The controller moves to a match only when asked: on a new search's first results, and on next or previous. It remembers the match it last moved to, with that search, and when results change under the same search it finds that match again by a key the source names (the channel's message id) and updates the counter without navigating. A search after one that found nothing, and closing the bar, start over at the first match. Document find already behaves this way.

## How it was found

A user report with a screen recording. It was reproduced on dev's deployed build with two test accounts: find at match 4 of 13, wheel to the bottom, another account posts. On main the list jumped back in 3 of 3 runs and in 1 of 1 split opens, and stayed put with no update (1 of 1). Breakpoints on the deployed bundle showed the channel-names memo re-running, then the results memo with new `data`, an unchanged `dataUpdatedAt`, and no search request.

## Prevention

`createFindBarController.test.ts` derives the same results again, reorders them, and empties and refills them, and checks that nothing navigates until next or previous. It fails on the old controller. It also covers searching the same words after a search that found nothing or after closing, and next after the bar was hidden and shown again, found by review of earlier versions of this fix. `thread-list.browser.e2e.ts` scrolls the fixture's list away with the wheel, derives the results again, checks that the scroll position and navigations are unchanged, then checks that Enter still moves. It fails on the old controller at the scroll check.

## Prior art

- [#13492](https://github.com/macro-inc/macro/pull/13492): solid-query turns structural sharing off, so an equal re-read reaches readers as a new object. This is the same identity churn; that fix kept the old reference at the query layer.
- [#13607](https://github.com/macro-inc/macro/pull/13607): a memo returning a new but equal object re-ran an `on(...)` effect on every publish. The consumer was fixed not to trust upstream identity.
- [#8942](https://github.com/macro-inc/macro/pull/8942): new objects for unchanged data remounted rows, fixed with `reconcile: 'id'`.
- [#13659](https://github.com/macro-inc/macro/pull/13659): the same controller, fixed for focus restoration. Its browser fixture holds this regression test.
