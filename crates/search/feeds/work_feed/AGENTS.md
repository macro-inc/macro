# work_feed

Home's combined work feed: one paginated, stacked, live-updating list of what
needs the viewer's attention plus work they recently did. This crate owns
Home's items, membership policy (`core/src/policy.rs`), stacking and primary
reason; paging, refill, notification loading, done/undo plumbing and live
batching belong to `crates/search/feeds/attention_feed`, candidate SQL to `crates/search/soup/soup`. Layers: [`core`](core/AGENTS.md).

## Checks

- `just rust-test -p work_feed_core`

## Gotchas

- A new candidate kind also needs Soup's `attention.rs` gates and hydration.
