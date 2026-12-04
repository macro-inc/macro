---
pr: 13536
title: "fix(calls): show a call's thread in its panel when its live event was missed"
date: 2026-12-03
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channel/Channel/Channel.tsx"
  - "apps/web/src/features/channel/Call/discussion/browser-test/call-thread.browser.e2e.ts"
  - "apps/web/src/features/channel/Call/discussion/browser-test/call-thread.tsx"
severity: user-facing
source: written
---

# fix(calls): show a call's thread in its panel when its live event was missed

[#13536](https://github.com/macro-inc/macro/pull/13536), merged 2026-12-03.

## Symptom

A person sent a message from a channel call's chat panel. The input cleared, but the message never appeared, though the server stored it as a reply in the call's thread. In a DM the panel showed the "Say hello" empty state. It was reported as the call chat not working with one person in the call.

## Root cause

In call-panel mode, `Channel` shows only timeline rows up to the call's row (`rowKeys`). For a channel timeline already loaded before the call, only the `call_root_posted` live event (`queries/messages/sync.ts`) brought that row in. The timeline query has `staleTime: Infinity`, so opening the panel read nothing again unless the timeline had been invalidated or dropped. The only recovery effect paged older, and a row newer than the cached first page can't be found that way.

## Fix

When the panel opens on a timeline loaded before it and the call's row is missing, it reads the loaded pages again once. It pages older only after that read settles, also when the read fails, and stops at an older page that fails. Each step is a phase of the panel's `channel.call-panel.view` flow and records `call.root_found`.

## How it was found

A user report, then production web and service traces: the post was accepted, and the DM timeline was never read again around the call. Reproduced on a local stack by holding the call's row out of the timeline.

## Prevention

Call-thread browser tests open the panel over a timeline read before the call started, with no live events: with and without an older page of history, with a failing reread over a long call whose row is on an older page, and with a failing older page, which is asked for only once (with its retry).

## Prior art

- [#8276](https://github.com/macro-inc/macro/pull/8276) `postmortems/2026/2026-10-19-pr8276-revalidate-cached-messages-after-reconnect.md`: a cached timeline reopened on a created-at delta missed changes. Same staleness from a push-only update path.
- [#7007](https://github.com/macro-inc/macro/pull/7007) `postmortems/2026/2026-09-25-pr7007-catch-up-on-comments-missed-while-the-tab-was-in.md`: a `staleTime: Infinity` query never recovers a missed push without an explicit catch-up.
- [#9764](https://github.com/macro-inc/macro/pull/9764) `postmortems/2026/2026-11-05-pr9764-keep-an-older-page-when-the-timeline-refreshes.md`: a refetch and an older-page read cancelled each other. This fix waits for its reread before paging older.
