# channels_outbound

Part of Chat: the adapters behind the `channels` ports. The Postgres repository, connection-gateway realtime delivery, contacts and notification dispatchers, share-permission and side-effect context adapters, and static-file uploads. Family guide: [`channels`](../AGENTS.md).

## Map

- `channel_name`: Batch channel-name resolution backed by Postgres.
- `connection_gateway_realtime`: Connection-gateway realtime adapter for channel side effects.
- `contacts_dispatcher`: Contacts adapter for channel side effects.
- `entity_access_comment_parents`: Entity-access adapter authorizing comment references by their parent.
- `notification_sender`: Notification adapter for channel notification side effects.
- `pg_agent_creations`: Postgres adapter for what a bot created for a person's request.
- `pg_channel_reference_share_permissions`: Postgres adapter for channel reference share-permission side effects.
- `pg_channel_search`: Postgres reads search uses for channel existence, membership and history.
- `pg_channels_repo`: Postgres repository for channels.
- `pg_side_effect_context`: Postgres context adapter for channel side-effect policy.
- `seed`: Raw channel inserts for seed tooling and tests; production writes go through the service.
- `static_file_media_uploads`: Static-file adapter that reserves channel media uploads.
- `static_file_pictures`: Static-file metadata adapter for channel pictures.

## Start here

- `src/pg_channels_repo.rs`: storage.
- `src/connection_gateway_realtime.rs`: realtime delivery.
- `src/channel_name.rs`: the viewer-dependent channel naming rule, batch name
  resolution and the SQL name search behind `name_search`
  (`src/channel_name/match_channel_names.sql`).
- `src/notification_sender.rs`: channel notification side effects.
- `src/pg_channel_reference_share_permissions/test/sql_types.rs` owns the
  test-query access-level codec; normal grant helpers use the public enum.

## Boundaries

  `channel_types` and `macro_user_id` (with `sqlx`),
  `notification_hex`, `static_file_service_client`.
  `search_service`, and `agent_harness`'s tests.

## Gotchas

- `match_channel_names.sql` spells each expression of
  `idx_user_address_parts_trgm` and `idx_macro_user_info_name_trgm` as the
  index does; change both together, or the planner stops using the index. Its
  candidate cap stays a literal, so a generic plan can hash the candidates.

## Checks

- `just rust-test -p channels_outbound --all-features` (`SQLX_OFFLINE` unset;
  requires local MacroDB). The fixtures live in `crates/comms/channels/fixtures`.
