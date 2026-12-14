# activity_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`activity`](../AGENTS.md).

## Map

- `kafka_activity_realtime`: Kafka transport for addressed activity announcements.
- `pg_activity_repo`: Postgres adapter for the `activity_events` table (MacroDB).
- `entity_access_audience`: Current-access adapter for activity reads and realtime recipients.

## Boundaries

Postgres and broker transports implement the activity ports. Current-access
audience checks use entity_access_core contracts with the host's primary-backed
service. Preserve query bytes, SQL aliases, session indexes and fixture paths.

CRM history source selection delegates to entity access; keep alias resolution
out of activity SQL. Each source uses the bounded entity-history index scan.

## Checks

- `just rust-test -p activity_outbound --all-features` (SQLX_OFFLINE unset, isolated local database).
