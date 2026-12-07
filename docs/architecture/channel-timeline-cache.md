# Channel timeline cache

The device cache keeps a local index of channel timelines, so a channel opens
from disk and pages without the server. It is copied from the calendar range
index and lives in the cache engine (`crates/local_cache/cache_core`), its storage
(`crates/local_cache/cache_turso`) and the two hosts (`crates/local_cache/cache_wasm`,
`apps/web/tauri/graphql_cache_plugin`). Live server updates arrive through
[channel timeline updates](channel-timeline-updates.md).

## Index (`cache-core`)

- `src/channel_timeline.rs`, `src/engine/channel_timeline.rs`: message and
  activity records project to rows ordered by the server `sortKey`, in a
  channel or thread scope.
- Coverage spans say which stretches were fully fetched. They are inclusive,
  with `TIMELINE_START`/`TIMELINE_HEAD` sentinels. A page is answered only
  inside the stretch holding its anchor, and an empty page at a stretch edge is
  a miss.
- Hidden rows (deleted replies, deleted roots without live replies) stay
  indexed, so reset and eviction still find their records.
- An eviction pass takes whole channels and stops at `MAX_EVICTED_ENTRIES`,
  since it holds the engine.
- Every network write drops the viewer's channel reads (`CHANNEL_READS`,
  `src/page_retention.rs`): the index answers them.

## What a write may store

- `src/channel_timeline/sequence.rs`, `src/channel_timeline/commit.rs` and
  `src/engine/channel_write.rs` decide it.
- Normalization stamps every message and activity with the `seq` field of the
  nearest enclosing response object. The stamp is a floor: the answer is at
  least that new.
- `admits` compares the stamp with the row, the tombstone or the channel's
  watermark. What is refused is dropped whole.
- A row exists only for a stamped record, so an answer without a `seq` never
  adds to a list or overwrites dated content.
- Every selection stamped by a `seq` uses the same message fragment; a partial
  one would date fields it did not bring.
- A `ChannelTimelineCommit` travels with the response that proves it
  (`NetworkWrite::channel`, or alone through `channel_timeline_commit`). It is
  stored in the records' transaction: coverage, watermark, removed ids as
  tombstones, or a reset.
- A streamed sync page holding a channel entry (`is_channel_entry`) takes the
  general write, whose admission compares sequences; the fast page write would
  merge an older read over a newer one.
- `src/engine/channel_changes.rs` reports the channels a transaction changed
  (`changed`, `reset`, `evicted`) to one listener after it commits: network
  writes, commits, evictions, and the enqueue, settlement and rollback of an
  optimistic write.
- `tests/channel_model.rs` runs generated sequences of answers, pushes,
  deletes, sends, reloads, resets and evictions against a reference server
  (`tests/support/channel_{server,device,model}.rs`, also run on disk by
  cache-turso). Raise `PROPTEST_CASES` after changing what a channel write
  admits.

## Sends whose answer was lost (`src/engine/pending_sends.rs`)

- A queued send's mutation uuid is its message's id. Once the message has
  arrived (a timeline row or a tombstone; a copy without a sequence changes
  nothing), the server's copy shows instead of the prediction, and for a reply
  also its root's, once that is at least as new as the arrival.
- Later mutations still show over it: they predict only the fields they
  change. Naming an entry (a reply in a root's preview) changes nothing of it,
  but leaves it out of their lists while the device cannot show it.
- This applies whenever the layers are rebuilt from the queue. A channel is not
  evicted while a send shows as its copy, since eviction rebuilds nothing.

## Storage (`cache-turso`)

- Storage 15 adds `channel_timeline`, `channel_removed`, `channel_coverage` and
  `channel_sync`, created empty by `upgrade_14_to_15`.
  `test_hooks::rewrite_as_storage_14` takes a file back to 14 for its step
  test.
- `src/storage/channel_timeline.rs` stores rows with the sequence of the write
  that stored them, tombstones in `channel_removed`, fetched-stretch coverage
  and the per-channel watermark. They are applied in the records' transaction,
  before the records.
- A generic record delete, or a record that stops projecting, drops its row and
  the coverage of that row's list.
- Page reads stay on `channel_timeline_scan_idx` and stop at the limit. A test
  pins VM steps, so a page costs the same in a 200-row and a 20,000-row
  channel.
- The tables are in `DERIVED_STORES` and their row types are projection
  inputs. A schema reset or a dropped row type clears all four with the
  records, so no stretch is claimed whose messages went. Projection changes
  rebuild existing rows from records on reopen and keep coverage and
  sequences.
- The browser database name carries the version (`s4.v4.t15`).
  `CACHE_STORAGE_VERSION` in
  `apps/web/src/lib/graphql-cache/worker/coordinator-protocol.ts` mirrors
  `STORAGE_SCHEMA_VERSION`.

## Hosts

- Web worker, `cache-wasm` `src/shell/channel_timeline.rs`: channel pages,
  commits, eviction and `onChannelsChanged`, the listener the worker pushes to
  every tab. A write or hydrate stores its `channelCommit` in the same
  transaction. The listener is installed again after a physical reset.
- Tauri, `graphql_cache_plugin` `src/engine/channel_timeline.rs`: the
  `graphql_cache_channel_timeline*` commands. `commands.rs` emits
  `graphql-cache://channels-changed` after each transaction that changes a
  channel. A binary without these commands makes the web host answer
  `unsupported`, and channels read over REST. A binary that predates
  `channelCommit` ignores it and answers no outcome.
- A write carrying a `channelCommit` is never written in the background:
  `write_in_background` writes it in the foreground. Its per-record sequences,
  not arrival order, decide what it may replace, and its coverage must land
  with its rows.
