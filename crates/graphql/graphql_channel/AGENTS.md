# graphql_channel

GraphQL inbound adapter for channel message reads, a person's own message
writes, and channel activity mutations. The normalized cache stores
`GraphqlChannelMessage` apart from Soup's thread-root projection.

- `src/user_query.rs`: user-scoped timeline, thread, item and change reads.
- `src/reads.rs`: request context over the REST messages service and access.
- `src/inputs.rs`: lossless microsecond/UUID timeline and import-aware cursors.
- `src/objects.rs`: message, thread, call and activity response mapping.
- `src/subscription.rs`: `channelTimelineUpdates`, the viewer's live changes in the `channelChanges` shape.
- `src/writes.rs`: send, edit, delete and react mutations for the web client's
  durable queue; each returns a `GraphqlChannelMessageWrite` (the message, for
  a reply its root with the thread summary that counts it, and their `seq`).

## Boundaries

- Depends on `messages_core` and `entity_access_core` ports; no SQL here.
  `complete_graph` flattens the read fields onto `GraphqlUser`.
- DSS inserts `ChannelGraphqlContext` for HTTP and websockets, with the same
  primary-backed messages service as REST. Mutations need a `ChannelWriteActor`
  (HTTP only) and a personal session: agents, bots and tokens use REST.
- DSS inserts `ChannelTimelineSubscriptions` over its process-local fan-out; the resolver reads no database and answers `SERVICE_UNAVAILABLE` while the process receives no updates.

## Checks

- `cargo test -p graphql_channel` and `-p complete_graph` (`SQLX_OFFLINE`
  unset); regenerate `static_assets/schema.graphql` after changing fields.

## Gotchas

- Read the channel sequence (`MessageReader::channel_seq`) before loading a
  page or message, so replay cannot skip a racing write.
- `channelMessage` answers `{ seq, message }` from one `get_entry`; a missing
  message is a null `message` beside its `seq`.
- Change pages keep `channel_changes`' reset, watermark, coalescing, removed
  identities and changed-reply roots.
- Reply keys include `import_order NULLS LAST`; keep microseconds, with UUIDs
  breaking equal-time ties.
- Map messages with `GraphqlChannelMessage::from_change` in both the changes page and the live update.
- Mutations are replayed by the client's queue, through `post_once`,
  `patch_once`, `delete_once` and `react_once`. `seq` is a floor every returned
  record includes (the write's own, or for a replay the channel's read before
  the message), never a `channelChanges` cursor.
- A written root returns with its thread summary, and a reply with its root,
  read back on primary. A reply's unreadable root is left out; an unreadable
  written root answers `SERVICE_UNAVAILABLE` so the queue replays the write.
- `MessageError::Contended` maps to `SERVICE_UNAVAILABLE`; the client keeps the
  write queued and retries without counting a failure.
