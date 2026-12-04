---
pr: 6995
title: "fix(channels): message links into the open channel navigate again"
date: 2026-09-25
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-channel/component/NewChannelBlockAdapter.tsx"
  - "apps/web/src/features/channel/Channel/ChannelDetail.tsx"
  - "apps/web/src/features/channel/Channel/link.ts"
  - "apps/web/src/features/channel/Channel/tests/channel-detail-navigation.test.tsx"
severity: user-facing
source: backfilled
---

# fix(channels): message links into the open channel navigate again

[#6995](https://github.com/macro-inc/macro/pull/6995), merged 2026-09-25.

## Symptom

Clicking a message mention chip whose target lives in the channel you already have open did nothing. MACRO-3649.

`openDocument` in `BlockLink.tsx` takes a "same block" fast path for a link into the currently open entity and navigates through the block orchestrator instead of the router:

```ts
const blockHandle = await blockOrchestrator.getBlockHandle(id);
await blockHandle?.goToLocationFromParams(params ?? {});
```

The legacy split block (`NewChannelBlockAdapter`) registers that method. The composable `ChannelDetail` behind the channels view and entity detail — added in c42521ad60 (#6762) — registered no handle at all, so `getBlockHandle` waited out its 5s `awaitBlockRegistered` timeout and the click silently no-opped.

## Root cause

_not recorded_

## Fix

- `ChannelDetail` registers a `channel` block handle with `goToLocationFromParams` and `goToLatest`, the same way `MarkdownDetail` does for documents.
- The surface target comes from a signal rather than a memo, so a handle navigation always produces a fresh request object — a repeat click on the same chip re-aims the highlight instead of being deduped away.
- Call params go through the handle too: `open_call_tab` selects the call tab, `join_call` also arms `ChannelCallAutoJoin` (previously `pendingJoin={() => false}`, so call deep links into an open channel were a second no-op).
- Both hosts now share one param decoder, `toChannelTargetRequest` in `channel/Channel/link.ts`.

## How it was found

_not recorded_

## Prevention

- New `channel-detail-navigation.test.tsx` drives a real orchestrator: a message link, a repeat of the same link, a thread reply, the host-supplied target, and the two call params.
- `bunx tsc --noEmit` and `just check` clean; the channel, block-channel and channels-view suites pass.
- Verified on the preview build against dev data: clicking a chip that links to an earlier message in the open channel scrolls to and highlights it, with no `awaitBlockRegistered` timeout in the console. The `/app/channel/<id>?channel_message_id=…` deep link (which redirects into the channels view) still lands on its target.

Made with [Cursor](https://cursor.com)

## Prior art

_not recorded_
