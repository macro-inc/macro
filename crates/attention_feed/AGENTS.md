# attention_feed

## What it is

The shared layer under Macro's attention feeds: Home's work feed
(`crates/work_feed`) and the notifications inbox
(`crates/notification_inbox`). It pages authorized, hydrated candidates with
their notifications; completes, reads and restores them; and batches realtime
changes into recomputes. Each feed keeps its own model on top.

## How it works

A feed builds a `CandidateRequest` and hands `FeedReader::page` a closure
turning each `Loaded` candidate into an entry (or dropping it); the reader
refills from later candidate pages. Done yields `Acknowledgment`s whose
`DoneReceipt` is the undo token. Subscriptions run `FeedTriggers` through
`live::coalesce` and recompute with `FeedReader::current`.

## Start here

- `src/domain/models.rs`: keys, revisions, cursors, receipts, candidates.
- `src/domain/reader.rs`: paging with refill, recompute by key,
  `reader::listed` (how a new notification would be listed).
- `src/domain/keying.rs`: which candidate a notification belongs to.
- `src/outbound/soup.rs`: the candidate source over Soup's attention query
  and `unread_keys`.

## Scope

- Not here: items, stacks and reasons → `crates/work_feed`; inbox rows →
  `crates/notification_inbox`; candidate SQL, access gates and hydration →
  `crates/soup`; notification storage → `crates/notification`.

## Recipes

- Change notification keying: `src/domain/keying.rs` and the matching
  `thread_keyed` SQL in `crates/soup/src/outbound/pg_soup_repo/attention.rs`,
  with tests on both sides.

## Checks

- `cargo test -p attention_feed --all-features`; feeds' tests use
  `test_support` (feature `test-utils`).

## Gotchas

- `CandidateRequest::read` picks the store: pages, unread counts and bulk
  clears read the replica; recomputes, undo, seen and done read the primary
  (`SoupCandidateSource::with_committed_reads`), or clients write stale state
  back over the Soup patch that announced the change.
  `src/outbound/soup/test.rs` pins the routing.
- Revision, cursor and undo-token JSON is a wire format clients hold across
  deploys; `src/domain/models/test.rs` pins it.
- Undo recomputes every key its token names on the primary, so GraphQL undos
  decode with `DoneReceipt::decode_at_most`; oversized tokens are refused
  before any write.
- Under `ThreadScoped`, a `channel_message` candidate reads its channel's
  notifications; the feed scopes them to the thread.

## Related

- Rules: `.agents/rules/rust/architecture.md` · Docs:
  `docs/guides/add-notification-kind.md`
