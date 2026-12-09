# graphql_notification_inbox

GraphQL adapter for the unified notifications inbox: `user.notificationInbox`,
`user.notificationInboxClears`, the done, clear, undo and seen mutations, and
the `notificationInboxUpdates` and `notificationInboxUnreadUpdates`
subscriptions. Row rules live in `crates/notifications/notification_inbox`. Shapes mirror
`graphql_work_feed`'s so the web's shared live feed client serves both.

## Gotchas

- `NotificationInboxEntry` has no `id` (it is per scope);
  `NotificationInboxRow.id` is the normalized key and must stay globally
  consistent.
- Every signed-in viewer holds `notificationInboxUnreadUpdates`, not only
  those with the inbox open. It batches triggers for a second and recounts
  only the groups a batch names; keep its per-batch work that cheap.
- Clears run on a tracked task (`run_started_clear` replies after a short
  wait); stalled ones resume through `recover_clears`, which the composition
  root spawns once.

## Checks

- After a schema change: `cargo run -p complete_graph --bin graphql_schema --
  static_assets/schema.graphql`, regenerate the web's GraphQL types, then
  `cargo x graphql-schema-compat`.
