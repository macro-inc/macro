# soup_realtime_outbound

## What it is

Part of the Soup query feature (Home/Recent/Signal): the adapters behind
`soup_realtime_core`'s ports.

## Start here

- `src/kafka_publisher.rs`: publishes recipient-targeted patches to
  `macro.soup`.
- `src/entity_access.rs`: expands entities to the users who can see them now,
  with one `EntityAudienceLookup` call per entity type in a batch.
- `src/agent_sessions.rs`: pull-request session lookups and
  `SoupWorkRegistrationSignal`, which the harness uses to patch registered
  work.

## Boundaries

- Depends on: `soup_realtime_core`, `agent_session_core`,
  `entity_access_core`, and `macro_event_broker_core`.
- Used by: `services/document_storage_service` and `services/agent_harness_service`.

## Checks

- `cargo test -p soup_realtime_outbound --all-features`
