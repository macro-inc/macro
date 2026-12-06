# attention_feed

The shared layer under Home's work feed (`crates/search/feeds/work_feed`) and the
notifications inbox (`crates/notifications/notification_inbox`): pages authorized, hydrated
candidates with their notifications; completes, reads and restores them; and
batches realtime changes into recomputes (`live::coalesce`). A feed hands
`FeedReader::page` a closure turning each `Loaded` candidate into an entry or
dropping it, and the reader refills from later candidate pages. Done yields
`Acknowledgment`s whose `DoneReceipt` is the undo token. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Gotchas

- `CandidateRequest::read` picks the store: pages, unread counts and bulk
  clears read the replica; recomputes, undo, seen and done read the primary
  (`SoupCandidateSource::with_committed_reads`), or clients write stale state
  back over the Soup patch that announced the change.
  `outbound/src/soup/test.rs` pins the routing. Mail's unread count
  (`outbound/src/mail.rs`) is not a candidate read: it goes through the email
  service, which reads the primary, so it sees the read it follows.
- Revision, cursor and undo-token JSON is a wire format clients hold across
  deploys; `core/src/models/test.rs` pins it.
- Undo recomputes every key its token names on the primary, so GraphQL undos
  decode with `DoneReceipt::decode_at_most`; oversized tokens are refused
  before any write.
- Under `ThreadScoped`, a `channel_message` candidate reads its channel's
  notifications; the feed scopes them to the thread.
- Notification keying is `core/src/keying.rs` plus the matching
  `thread_keyed` SQL in `crates/search/soup/soup/outbound/src/pg_soup_repo/attention.rs`;
  change both, with tests on both sides.

## Checks

- `cargo test -p attention_feed_core -p attention_feed_inbound -p attention_feed_outbound --all-features`; feeds' tests use
  `test_support` (feature `test-utils`).

New notification kind: `docs/guides/add-notification-kind.md`.
