# messages_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`messages`](../AGENTS.md).

## Map

- `broker`: Broker envelopes and message publication.
- `connection_gateway`: Authorized websocket delivery.
- `entity_access_audience`: Current audience capabilities from the entity access service.
- `notification_sender`: Contextual notification transport.
- `pg_annotation_repo`: Postgres persistence for PDF annotation geometry.
- `pg_discussion_context`: Parent and thread audience facts.
- `pg_message_repo`: Postgres persistence for the shared message store.
- `record_merge`: Discussions and mentions that follow a merged CRM record.
- `static_media_sizes`: Displayed sizes of uploaded images and videos, read from their files.

## Boundaries

- SQLx AccessLevel codecs are private to the discussion-context adapter; public
  signatures retain the canonical entity-access type through exhaustive conversions.
- Message writes take the process-wide parent admission (four per `(entity type, id)`; a two-second wait is retryable `MessageError::Contended`) before a connection, and hold it through commit; caller-owned transactions admit first.
- Channel writes append to the change log (SQL in `channel_change_db_utils`) as the last statement before commit, under a five-second lock timeout; other parents run no extra statements.
