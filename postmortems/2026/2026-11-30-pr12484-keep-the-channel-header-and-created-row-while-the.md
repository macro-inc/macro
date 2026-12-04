---
pr: 12484
title: "fix(channels): keep the channel header and created row while the cache comes and goes"
date: 2026-11-30
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Message/tests/channel-created-indicator.test.tsx"
  - "apps/web/src/lib/core/context/channels.test.tsx"
  - "apps/web/src/lib/core/context/channels.ts"
  - "apps/web/src/lib/queries/channel/tests/filling-directory.ts"
severity: user-facing
source: backfilled
---

# fix(channels): keep the channel header and created row while the cache comes and goes

[#12484](https://github.com/macro-inc/macro/pull/12484), merged 2026-11-30.

## Symptom

_not recorded_

## Root cause

When the GraphQL cache goes away or comes back (an outage while another context holds its database, and the end of that outage), `createAppChannelDirectory` starts a new, empty channel directory. Until the new one answers, every channel lookup reads `pending`, so everything that reads the channel through `useChannel` disappears: the header's Ask Macro and Invite buttons, the "Channel … created" row, the channel name in the composer's placeholder and, on touch, the title, which falls back to "New Channel". They came back as new elements 0.1 to 1.1 s later, once per transition, so a cache that keeps dropping out makes them blink every second or two.

## Fix

`useChannelLookup` keeps a channel it found while the directory reads `pending` again, for the same login (session and user) and channel id, and takes the directory's next answer, loaded or missing, as soon as there is one. `useChannel` and `useChannelCanCall` read through it. `useChannelLastViewed` keeps reading the directory's own answer, because a kept record says nothing of a view made since, so an open still waits for the server's last view. A `missing` answer still hides the channel at once, and nothing carries over to a signed-out or pending session, a new login, or another channel id. The tests share one filling directory from `queries/channel/tests`.

Reproduced on dev by holding the cache's OPFS owner lock from a second tab while the channel reloaded, then releasing it: every screencast frame from just before the cache came back.

| | Desktop | 390px |
| --- | --- | --- |
| Before |  |  |
| After |  |  |

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Message/tests/channel-created-indicator.test.tsx`
- `apps/web/src/lib/core/context/channels.test.tsx`
- `apps/web/src/lib/queries/channel/tests/filling-directory.ts`

## Prior art

_not recorded_
