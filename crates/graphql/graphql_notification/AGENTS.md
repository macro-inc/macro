# graphql_notification

GraphQL inbound adapter for Notifications: the notification object type, the
DataLoader-backed entity notification edge (`load_entity_notifications`) most
object types embed, typed event payloads (`src/notification_event/`, one file
per kind), mark read/unread mutations and the `notificationUpdates`
subscription. Generation, storage and delivery are `crates/notifications/notification`.

## Checks

- `just rust-test -p graphql_notification`
- `just rust-test -p complete_graph sdl_test::schema_types_and_fields_have_descriptions`:
  document `#[Object]` impl blocks, which supply the type description.

## Gotchas

- Read a notification's type from `targetEntityType` (canonical
  `GraphqlEntityType`). `entityType` keeps its `GraphqlSoupEntityType` output
  for deployed clients (changing it fails `just x graphql-schema-compat`) and
  returns `OUTSIDE_SOUP` for targets outside Soup; delete that value no earlier
  than 2026-12-15, after the field is gone.
- `src/notification_event/whatsapp_group_stub.rs` is an uninhabited,
  schema-only union member kept because released clients spread it; it and
  `GraphqlEntityType::WhatsappGroup` may be deleted after 2026-11-30.
- `activeNotificationIds` answers invalid input with `BAD_USER_INPUT` and a
  storage failure with `INTERNAL_SERVER_ERROR`, `timedOut: true` on timeout.
