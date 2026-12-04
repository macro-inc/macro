# soup_realtime

## What it is

Keeps cached Soup results (Home, Recent, Signal) live: turns document, project,
chat, email, channel, property, call, time entry and agent session Kafka events
into recipient-targeted Soup patches on `macro.soup`, and fans those out to
instance-local, user-keyed subscriptions. No composition root; starts no tasks.

## Start here

- `src/domain/service.rs`: resolves a patch batch's current accessors in one
  lookup and publishes one `Patch` per recipient.
- `src/domain/models.rs` + `src/domain/ports.rs`: `Patch<Entity>` and the ports.
- `src/inbound/kafka_consumer.rs`: maps each source event to
  `Patch::Updated`/`Patch::Deleted` (`consumer` feature).
- `src/outbound/soup_consumer.rs`: `SoupRealtimeConsumerService`, consuming
  patches into per-user subscriptions.
- `src/outbound/entity_access.rs`: one `EntityAudienceLookup` call per entity
  type in a batch; `src/outbound/agent_sessions.rs`: session list signals.

## Scope

- Not here: Soup query and filter logic → `soup`; what is filterable or
  cacheable per entity → `soup_filter_projection`.

## Boundaries

- Depends on: `macro_event_broker`, `macro_event_topics`, `model-entity`,
  `model_owner`, and feature-gated domain crates (`consumer` pulls `rdkafka`,
  `outbound` pulls `entity_access`).
- Used by: `complete_graph`, `graphql_soup`, `attention_feed`.

## Recipes

- Add a source event: map it in `src/inbound/kafka_consumer.rs` → adjust
  `src/domain/service.rs` if access expansion differs → test in
  `src/inbound/kafka_consumer/test/`.

## Checks

- `cargo test -p soup_realtime` (`SQLX_OFFLINE` unset).

## Gotchas

- Patches publish in batches of up to 500 (`NOTIFY_BATCH_SIZE`), retried as a
  unit. An event's offset commits when every batch is published or one fails
  five times (the rest is logged and dropped); shutdown mid-event redelivers,
  so downstream consumers must tolerate duplicate patches.
- Recipients come from current access when processed, so a hard-deleted entity
  reaches no one by lookup. Events that remove access name the users who lost
  it (`participant_user_ids`, `lost_access`), and they get patches through
  `SoupRealtimePatch::with_named_recipients` / `only_for_former_accessors`.
- The audience lookup answers channels from a roster cache up to 10 s old, so
  membership events read the roster uncached
  (`UserAccessExpander::current_accessors`); a member re-added before the event
  is consumed hears only the update.
- A removed channel member gets `Updated` for team or public channels (still
  openable) and `Deleted` for private channels and DMs.
- Property definition and option lifecycle events are ignored: they don't name
  every affected entity. Channel threads use their channel as access source.
- Only `agent_session.opened` and `agent_session.deleted` patch sessions here;
  list-field changes come from the harness through `agent_session`'s
  `SessionListRealtime` and `SoupSessionListSignal`.
- Every `macro.time_entries` event refreshes its task's document row; it is the
  only way a Time logged total reaches other viewers live.
- Call attendance patches go only to the viewer whose attendance changed; call
  deletion goes to prior viewers because current grants are gone.

## Related

- [README.md](README.md)
