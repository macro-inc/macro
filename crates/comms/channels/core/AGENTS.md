# channels_core

The domain: models, ports and services. No I/O. Family guide: [`channels`](../AGENTS.md).

## Map

- `access_requests`: Requests to join a private or team channel.
- `activity`: Event-to-activity mappings for this domain.
- `agent_dm`: Private, durable conversations between one user and one agent persona: the direct kind of `ChannelAgent`(sup…
- `broker_events`: Kafka event models for the `macro.channels` topic.
- `channel_agents`: Agent personas that converse in a channel.
- `channel_names`: The viewer-aware channel name port.
- `channel_search`: Channel existence, membership and history reads for search.
- `dm`: Direct-message identity and batch commands.
- `entity_mutation`: Unified entity-mutation capability impls.
- `events`: Domain events emitted by channel workflows.
- `group_mentions`: Channel audience policy for authored group mentions.
- `historical`: Silent historical creation commands and shared atomic DM creation policy.
- `list_service`: Legacy channel list service implementation.
- `media_upload`: Reserved uploads for images and videos attached to channel messages.
- `mention_events`: Kafka event models for the `macro.mentions` topic.
- `outside_members`: The members a viewer wouldn't know a named channel by, which search matches.
- also: `message_delivery`, `models`, `ports`, `reference_sharing`, `service`, `side_effects`, `teammate_dms`, `soup`

## Boundaries

- Event envelopes and broker ports come from `macro_event_broker_core`; keep
  adapter activation separate in dev-dependencies and composition roots.
- Message contracts and envelopes come from `messages_core`; its `broker`
  feature includes ports without activating `messages_outbound`. Keep delivery
  adapter activation at composition roots.
  channel enums re-exported by `models`; only adapters enable
  their SQLx derives.
- `src/soup.rs` owns conversions of local channel domain models into Soup.
