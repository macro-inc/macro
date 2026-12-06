# graphql_notification_inbox

GraphQL adapter for the unified notifications inbox: `user.notificationInbox`,
`user.notificationInboxClears`, the done, clear, undo and seen mutations, and
the `notificationInboxUpdates`, `notificationInboxUnreadUpdates` and
`navigationUnreadUpdates` subscriptions. Row rules live in
`crates/notifications/notification_inbox`. Shapes mirror
`graphql_work_feed`'s so the web's shared live feed client serves both.

## Gotchas

- `NotificationInboxEntry` has no `id` (it is per scope);
  `NotificationInboxRow.id` is the normalized key and must stay globally
  consistent.
- Every signed-in viewer holds `navigationUnreadUpdates` (older clients
  `notificationInboxUnreadUpdates`), not only those with the inbox open. It
  batches triggers for a second, recounts only the groups a batch names and
  counts Mail only when one is an email thread; keep per-batch work that
  cheap. Each number is the row count of its view's unread list: change a
  list's filter and its count together (`navigation_unread.rs`).
- A failed Mail count never ends the stream (an ended stream makes every
  client subscribe again, each a full inbox count): `mail` stays at its last
  value, null at first, and is counted again after `MAIL_RETRY_AFTER`.
- `notification_inbox.unread_drift_checks{view,outcome}` compares the
  maintained counts with a full count every 15 minutes, on one stream in
  `DRIFT_CHECKED_STREAMS`: a full count is the dearest read here.
- Clears run on a tracked task (`run_started_clear` replies after a short
  wait); stalled ones resume through `recover_clears`, which the composition
  root spawns once.

## Checks

- After a schema change: `cargo run -p complete_graph --bin graphql_schema --
  static_assets/schema.graphql`, regenerate the web's GraphQL types, then
  `cargo x graphql-schema-compat`.
