# soup_realtime_outbound

The adapters behind `soup_realtime_core`'s ports. Family guide: [`soup_realtime`](../AGENTS.md).

## Map

- `entity_access`: Current entity-access expansion adapter.
- `kafka_publisher`: Kafka-backed realtime Soup publisher adapter.
- `agent_sessions`: Session dependencies for PR updates.
- `crm_records`: CRM record field edits, archive and restore, carried to the
  record's viewers.

## Start here

- `src/kafka_publisher.rs`: publishes recipient-targeted patches to
  `macro.soup`.
- `src/entity_access.rs`: expands entities to the users who can see them now,
  with one `EntityAudienceLookup` call per entity type in a batch.
- `src/agent_sessions.rs`: pull-request session lookups and
  `SoupWorkRegistrationSignal`, which the harness uses to patch registered
  work.

## Boundaries

- Depends on the core ports of `soup_realtime_core`, `entity_access_core`,
  `macro_event_broker_core`, `agent_session_core` and `crm_core`, never on
  their adapters.

## Checks

- `just rust-test -p soup_realtime_outbound --all-features`
