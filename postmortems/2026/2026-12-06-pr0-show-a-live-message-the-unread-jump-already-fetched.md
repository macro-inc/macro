---
pr: 0
title: "fix(messages): show a live message the unread jump already fetched"
date: 2026-12-06
area: "messages"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/messages/sync.ts"
  - "apps/web/src/lib/queries/messages/tests/sync.test.ts"
severity: user-facing
source: written
---

# fix(messages): show a live message the unread jump already fetched

[#0](https://github.com/macro-inc/macro/pull/0), merged YYYY-MM-DD.

## Symptom

A person with a conversation open sometimes never saw a message someone else
posted there until they reloaded. Channels end-to-end MSG-06 and MEM-05 failed
on `main` this way (5 of 310 runs from 2026-12-02 to 2026-12-06).

## Root cause

`applyMessage` in `messages/sync.ts` inserted a posted message only when
`getTargetMessage` found no copy of it, and that lookup searches every root
view, including the by-id query the channel's unread jump runs for an unread
message that isn't loaded. When the message's notification reached the page
before its `message_update` (the post's realtime send comes last, after its
other side effects, and took 300 to 500 ms on a loaded stack), the unread jump
had already fetched the message by id. The live event then found that copy,
patched it, and never put the message in the timeline. The page made no later
read that would add it.

## Fix

When a posted top-level message is already in a root view, `applyMessage` now
also places that copy in the other root views, by its time and only where that
time is loaded, before patching it. A view that has the message keeps it, a
deleted copy is not spread, and a copy held only by an open thread is still
just patched, so a root never enters the timeline with a made-up thread
summary.

## How it was found

Traces of the failing CI runs: the page received the `message_update` frame 56
and 70 ms after its by-id read of the same message returned, and the message
never rendered.

## Prevention

`messages/tests/sync.test.ts` "shows a root post the unread jump already
fetched by id, in time order" fails on the old code for every parent type, and
on a version that put the copy at the bottom. MSG-06 and MEM-05 stay as they
are in the channels end-to-end suite.

## Prior art

- [#7189](https://github.com/macro-inc/macro/pull/7189) `postmortems/2026/2026-09-29-pr7189-channel-unread-notification-behavior.md`: added the unread jump's by-id read, the second copy this race needs.
- [#8276](https://github.com/macro-inc/macro/pull/8276) `postmortems/2026/2026-10-19-pr8276-revalidate-cached-messages-after-reconnect.md`: an open timeline is read again only on reconnect or reopen, so a live event it drops stays missing.
