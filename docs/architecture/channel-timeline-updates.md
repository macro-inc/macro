# Channel timeline updates

The `channelTimelineUpdates` GraphQL subscription streams a viewer's live
channel changes in the `channelChanges` shape. Every serving process receives
each update once and hands it to its own subscribers from memory; no
subscriber triggers a database read.

```text
message write / call / activity
  -> ChannelTimelineRealtime / TimelinePublisher   (hydrate once, participants read)
  -> macro.channel_timeline (Kafka, keyed by channel)
  -> ChannelTimelineFanout in each DSS process      (ungrouped consumer)
  -> ChannelTimelineSubscriptions -> channelTimelineUpdates subscribers
```

## Publishing (`crates/comms/messages`)

- `core/src/timeline_updates.rs`: `ChannelTimelineRealtime` wraps channel
  realtime delivery, hydrates each sequenced change once with
  `load_message_changes`, and publishes it to the participants the delivery
  read. `ChannelActivityUpdates` publishes sequenced activity the same way.
- Every composition root of `ChannelMessageDelivery` wraps its realtime in
  `ChannelTimelineRealtime`; a writer that doesn't publishes nothing to the
  subscription.
- Some writes advance the sequence with no update: call end and delete, the
  call cleanup trigger for a removed user, and historical-import resets.
  Subscribers catch up at the gap the next update shows, or on reconnect.
- `core/src/events.rs` holds the `macro.channel_timeline` event,
  `outbound/src/channel_timeline.rs` its broker publisher, and
  `inbound/src/channel_timeline.rs` the ungrouped consumer (feature
  `consumer`). The publisher sizes records for Kafka's default limit. An update that is too
  large, or over the broker's own limit, goes out `truncated`: it carries only
  the position to catch up to, as a hint to read the changes page. A large
  audience is split across records. Any other failed publish is lost, and
  clients catch up.
- The topic is internal: `ChannelTimelineTopicEvent` answers `Access::Internal`
  (`event_access`) and `event_stream` lists it in `INTERNAL_TOPICS`, so it never
  reaches the public event stream or webhooks.

## Serving (`services/document_storage_service`)

- `ChannelTimelineFanout` (`messages_core` feature `realtime`) reads the topic with an
  ungrouped consumer on the consumer tracker. It opens and retries the topic
  inside its task, so startup never waits on it, and it refuses subscribers
  until it runs, so a missing topic neither stops the process nor leaves a
  subscriber waiting in silence.
- Each update is mapped once per process and shared by every subscriber.
- `ChannelTimelineSubscriptions` reaches GraphQL through
  `insert_graphql_context_data`. Channel message delivery is wrapped in
  `ChannelTimelineRealtime`, and `TimelinePublisher` publishes sequenced
  channel activity with one participant read per channel batch.

## Subscribing (`crates/graphql/graphql_channel`)

- The resolver answers `SERVICE_UNAVAILABLE` until the process receives
  updates.
- It errors when the subscriber falls behind. Clients then resubscribe and
  catch up with `channelChanges`.
- Messages are mapped with `GraphqlChannelMessage::from_change` in both the
  changes page and the live update, so the two never diverge.
