# graphql_notification_inbox

## What it is

Belongs to the unified notifications inbox. This crate is the GraphQL
inbound adapter exposing `user.notificationInbox` and
`user.notificationInboxClears`, the done, clear, undo and seen mutations, and
the `notificationInboxUpdates` subscription, and the
`notificationInboxUnreadUpdates` subscription behind the sidebar's unread
counts. Its shapes mirror `graphql_work_feed`'s so the web's shared live feed
client serves both.

## Start here

- `src/objects.rs`: page, entry, row and patch objects.
- `src/inputs.rs`: scope, row type and mutation inputs with their limits.
- `src/subscriptions.rs`: realtime patches, batched by `attention_feed`'s
  `live::coalesce` with `FiledEntity` triggers; and the unread counts stream,
  which sends the whole inbox's unread rows by kind (`count`), and how many of
  them Chat shows (`chatCount`), when it opens and again only when they change.
- `src/context.rs`: `NotificationInboxGraphqlContext`. It also runs the
  clears a request starts (`run_started_clear`: on a tracked task, replying
  after a short wait) and resumes stalled ones (`recover_clears`, spawned
  once by the composition root).

## Scope

- Owns: GraphQL types, resolvers and subscription for the inbox.
- Not here: row rules and inbox membership → `crates/notifications/notification_inbox`;
  notification content → `crates/graphql/graphql_notification`.

## Boundaries

- Depends on: `notification_inbox`, `attention_feed` (inbound feature),
  `graphql_notification`, `graphql_soup`, `graphql_common`.
- Used by: `complete_graph` (schema composition).

## Checks

- `cargo test -p graphql_notification_inbox`
- After changing the schema: regenerate `static_assets/schema.graphql`
  (`cargo run -p complete_graph --bin graphql_schema -- static_assets/schema.graphql`)
  and the web's generated GraphQL types, then `cargo x graphql-schema-compat`.

## Gotchas

- `NotificationInboxEntry` has no `id` (it is per scope); `NotificationInboxRow.id`
  is the normalized key and must stay globally consistent.
- Every signed-in viewer holds `notificationInboxUnreadUpdates`, not only
  those with the inbox open. It batches triggers for a second and recounts
  only the groups a batch names; keep whatever it does per batch that cheap.

## Related

- Rules: `.agents/rules/rust/architecture.md`
