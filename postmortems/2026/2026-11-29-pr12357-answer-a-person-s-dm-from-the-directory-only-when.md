---
pr: 12357
title: "fix(channels): answer a person's DM from the directory only when no removal can be missing"
date: 2026-11-29
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/docs/graphql-normalized-cache-plan.md"
  - "apps/web/src/features/channel/Call/tests/start-channel-call-roster.test.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRail.test.tsx"
  - "apps/web/src/features/channels-view/components/rail/next/SectionChannelsDialog.test.tsx"
  - "apps/web/src/lib/core/context/channels.test.tsx"
  - "apps/web/src/lib/core/util/open-direct-message.test.ts"
  - "apps/web/src/lib/core/util/open-direct-message.ts"
  - "apps/web/src/lib/queries/channel/directory-core.ts"
  - "apps/web/src/lib/queries/channel/directory.test.tsx"
  - "apps/web/src/lib/queries/channel/directory.ts"
  - "apps/web/src/lib/queries/channel/get-or-create-dm.ts"
  - "apps/web/src/lib/queries/channel/tests/direct-message-with-person.test.ts"
  - "apps/web/src/lib/queries/channel/tests/existing-direct-message.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
severity: user-facing
source: backfilled
---

# fix(channels): answer a person's DM from the directory only when no removal can be missing

[#12357](https://github.com/macro-inc/macro/pull/12357), merged 2026-11-29.

## Symptom

_not recorded_

## Root cause

Follow-up to #11842, which lets opening a person's DM answer from the channel directory instead of asking the server. Two cases answered wrongly:

- **A deleted DM opened as if it still existed.** The directory answered once `complete() && viewsCurrent()`. `viewsCurrent` turns true once a channel-lane pass that started after the page loaded has finished, and never goes back. The in-memory directory has no soup subscription, so it never hears of a removal after its pages were read. The cached directory misses every removal published while no soup update reaches the cache: the socket is not yet connected or is closed, a subscription has ended, or the cache is unavailable.
- **The DM with yourself, or one you left.** `directMessageWithPerson` could return a DM for the viewer's own id, and a DM whose record says the viewer is no longer a participant.

## Fix

A new `ChannelDirectory.removalsCurrent()` says whether a channel removed since the page loaded can still be listed. `existingDirectMessage` answers from the directory only when `complete() && removalsCurrent()`. Otherwise it asks the server, as it did before #11842.

```
subscription lifecycle (cached client)
  set with the cache host attached + socket open ─▶ liveSince = now + 5 s
  socket closed                                  ─▶ liveSince = undefined
  a subscription's error result or end         ─▶ liveSince = undefined,
                                                    set not attached; a new
                                                    set attaches on the next
                                                    foreground/online signal
  an update the cache failed to take            ─▶ liveSince = now + 5 s
  unsubscribe (replace, pagehide, dispose)       ─▶ liveSince = undefined
  cache host disabled                            ─▶ reads as undefined

cached directory     removalsCurrent = viewsCurrent && passStartedAt > liveSince
in-memory directory  removalsCurrent = false
static / empty       removalsCurrent = true
```

The lifecycle keeps the state itself, so it does not depend on events. Before the first connection, `liveSince` is undefined. `liveSince` starts 5 s after the socket is acknowledged (or a set attaches on an open socket): graphql-ws reports the connection on the server's acknowledgement, before it sends the subscriptions, and the server starts listening only once it reads them. A subscription that fails or ends clears it, and a socket reconnect does not bring it back: only attaching a new set does, which every such loss arms for the next foreground or online signal. An update the cache failed to take (`cacheEffectsApplied: false`) restarts it from that moment, since the subscription still delivers what follows; a late result of a replaced set, which urql can route to the new one, then only restarts the count. Each subscription is piped through wonka's `onEnd`, because urql passes a server completion that came before any result on only as the end of the source, and gives no end after GraphQL errors. A late close from a disposed socket only reaches that socket's own lifecycle.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Call/tests/start-channel-call-roster.test.tsx`
- `apps/web/src/features/channels-view/components/rail/ChannelsRail.test.tsx`
- `apps/web/src/features/channels-view/components/rail/next/SectionChannelsDialog.test.tsx`
- `apps/web/src/lib/core/context/channels.test.tsx`
- `apps/web/src/lib/core/util/open-direct-message.test.ts`
- `apps/web/src/lib/queries/channel/directory.test.tsx`
- `apps/web/src/lib/queries/channel/tests/direct-message-with-person.test.ts`
- `apps/web/src/lib/queries/channel/tests/existing-direct-message.test.ts`
- `apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.test.ts`
- `apps/web/src/lib/service-clients/service-storage/graphql-soup.test.ts`

## Prior art

_not recorded_
