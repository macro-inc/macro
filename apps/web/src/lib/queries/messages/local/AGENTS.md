# Channel local sync (web client)

The channels client for devices that keep channels in the GraphQL cache engine
(`enable-channel-local-sync`). The engine decides what is stored, from each
answer's `seq` floor and its commit; this code decides only when to ask the
server and what a view shows. With the flag off, on a host without the channel
commands, and for non-channel parents, the REST path in `../` runs untouched.
How it works, how a write ends, and every gotcha:
[channel local sync](../../../../../docs/channel-local-sync.md).

## Start here

- `channel-sync.ts`: the per-host factories every caller goes through.
- `channel-sync-runtime.ts` follows channels; `channel-pages.ts`,
  `channel-thread.ts` read; `channel-writes.ts` writes; `channel-prewarm.ts`
  fetches ahead and evicts.
- `../channel-timeline-source.ts` (`useChannelReadPath`) picks device or REST
  once per mount; `../device-writes.ts` handles a device write's side effects.

## Checks

- `bun run test -- src/lib/queries/messages` (from `apps/web`);
  `tests/channel-sync-convergence.test.ts` must pass before changing the
  follow rules, and `tests/channel-engine.ts` stays in step with the engine.
- `bunx oxlint --type-aware apps/web/src/lib/queries/messages` (repository root).
- End to end: `apps/web/tests/channels-e2e/README.md`, with
  `VITE_ENABLE_CHANNEL_LOCAL_SYNC=true`.

## Gotchas

- A `paused` host stays the channels' host: never read or write around its queue.
- Only the device says where its watermark is; never take it from an
  acknowledgement or a view's read.
- Every message selection under a `seq` uses `ChannelMessageFields` (a reply
  preview `ChannelMessageBaseFields`); read a page and a thread separately.
- A write goes out only through the queue (`onlyQueued`, `takeTurn`); a queued
  write predicts only the fields it changes (`threadOnly`).
- Never import `account-scope` or `queries/client` here: `graphql-soup.ts`
  imports `channel-sync.ts`.
- `effect` only in `channel-sync-runtime.ts`, `channel-writes.ts`,
  `channel-prewarm.ts` and their effect tests (FE-46).
- Channel queries abort through `firstOrAborted`; capture a write's trace
  before any await.
