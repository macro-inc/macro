# properties_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`properties`](../AGENTS.md).

## Map

- `entity_info_queries`: Cross-entity lookup query helpers (document names, user profile pictures).
- `entity_properties_get_query`: Queries to read the properties attached to entities.
- `entity_property_queries`: General entity property query helpers.
- `metadata_queries`: Queries for entity metadata (documents, threads, projects) read from macrodb.
- `notification_service`: Notification service implementation for properties.
- `permission_queries`: Permission-related query helpers.
- `permission_service`: Permission service implementation for properties.
- `pg_codec`: PostgreSQL codecs shared by property storage adapters.
- `properties_pg_repo`: PostgreSQL implementation for properties repository.
- `property_definition_queries`: Property definition query helpers.
- `property_option_queries`: Property option query helpers.
- `query_error`: Typed failures of the property queries that transactional writers compose.
- `record_merge`: Property values and references that follow a merged record.
- `record_removal`: The values a record deleted for good held itself.
- `status_catalogs`: A catalog's switch to its own copies of the built-in Statuses on its first edit of one, reads that show a built-in as its catalog's copy, and the repoint job's storage (`status_catalog_repoints`).
- `status_facts`: The group and source every Status write stores with its value, and the legacy write's catalog option lookup.
- `tag_promotion_queries`: Queries that move a personal label into a team tag set.
- also: `task_property_queries`, `whole_day_dates`, `database_definition_writer`, `database_cell_writer`, `database_option_writer`

## Storage types

- `src/pg_codec.rs` owns PostgreSQL `PgDataType` and `PgEntityType` wrappers
  around the original `properties_types` enums. Keep domain ports and response
  DTOs on those original types; convert at persistence boundaries.
- The codecs preserve enum labels, scalar and array type names, strict decoding
  and null encoding. Their pure tests live in `src/pg_codec/test.rs`.
- Other persistence adapters may reuse these hidden storage wrappers. Domain
  cores must not depend on this adapter to obtain a property model.
