# graphql_notification

## What it is

Backs the Notifications feature: the GraphQL inbound adapter for the
notification object type, the DataLoader-backed entity notification edge,
mutations and the realtime subscription.

## Start here

- `src/objects.rs`: `GraphqlNotification` and `load_entity_notifications`,
  the edge most other object types embed.
- `src/notification_event.rs` and `src/notification_event/`: typed
  `GraphqlNotifEvent` payloads, one file per event kind.
- `src/subscriptions.rs`: the `notificationUpdates` subscription.
- `src/mutations.rs`: mark read or unread for an entity or explicit ids.
- `src/active_notification_ids.rs`: `GraphqlUser.activeNotificationIds`,
  read through `ActiveNotificationIdsGraphqlContext` in request data.

## Scope

- Owns: GraphQL types, resolvers and subscriptions for notifications and the
  notification edge.
- Not here: generation, storage and delivery → `crates/notification`,
  `crates/notification_state`.

## Boundaries

- Depends on: `notification`, `notification_state` (`graphql` feature),
  `model_notifications`, `graphql_common`.
- Used by: `complete_graph` (schema composition), `graphql_work_feed`,
  `graphql_notification_inbox`.

## Recipes

- Add an event payload: the domain event in `crates/notification` →
  `src/notification_event/<kind>.rs` → wire it in
  `src/notification_event.rs`.
- Add a mutation: `src/mutations.rs` → the `notification` domain port.

## Checks

- `cargo test -p graphql_notification`
- `cargo test -p complete_graph sdl_test::schema_types_and_fields_have_descriptions`:
  document `#[Object]` impl blocks, which supply the type description.

## Gotchas

- Read a notification's type from `targetEntityType` (canonical
  `GraphqlEntityType`). `entityType` keeps its `GraphqlSoupEntityType` output
  for deployed clients (changing it fails `cargo x graphql-schema-compat`) and
  returns `OUTSIDE_SOUP` for targets outside Soup; delete that value no
  earlier than 2026-12-15, after the field is gone.
- `src/notification_event/whatsapp_group_stub.rs` is an uninhabited,
  schema-only union member kept because released clients spread it; it and
  `GraphqlEntityType::WhatsappGroup` may be deleted after 2026-11-30.
- `activeNotificationIds` answers invalid input with `BAD_USER_INPUT` and a
  storage failure with `INTERNAL_SERVER_ERROR`, `timedOut: true` on timeout.

## Related

- `.agents/rules/rust/architecture.md`, `crates/notification/AGENTS.md`
