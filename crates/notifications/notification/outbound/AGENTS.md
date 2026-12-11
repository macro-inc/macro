# notification_outbound

Part of Notifications: adapters behind the `notification_core` ports, one file per concern: `fanout_realtime.rs` + `kafka_realtime.rs` (live WebSocket fan-out), `mobile.rs` + `sns_endpoint.rs` (push), `email.rs` + `digest_batcher.rs` (digest emails; `email.rs`'s `SignedUnsubscribeLinks` signs the domain's `models/signing.rs` unsubscribe placeholders per recipient), `repository.rs` (owned Postgres queries), `withdrawal.rs` (durable suppression), `item_preferences.rs` (owner-scoped single and atomic bulk snooze/mute, and a channel's mentions-only level), `retention.rs` (bounded 30-day cleanup). Family guide: [`notification`](../AGENTS.md).

## Map

- `active_notification_ids`: PostgreSQL reads of a user's active notification ids.
- `agent_session_settings`: PostgreSQL storage for users' per-session agent notification settings.
- `bulk_action`: PostgreSQL storage for bulk actions and their ledgers.
- `channel_settings`: PostgreSQL storage for users' per-channel notification settings.
- `device_registration`: Database adapter for device registration operations.
- `digest_batcher`: Redis-backed implementation of [DigestBatcher].
- `email`: Email notification adapter.
- `fanout_notification_realtime`: Notification status update fanout across multiple realtime publishers.
- `fanout_realtime`: Realtime notification fanout across multiple delivery adapters.
- `item_preferences`: Postgres persistence for user-owned item notification preferences.
- `kafka_notification_realtime`: Kafka-backed notification status update publication.
- `kafka_realtime`: Kafka-backed realtime notification delivery.
- `websocket`: Uses `connection_gateway_client`.
- `last_online_checker`: Implementation of [LastOnlineChecker] that delegates to [LastOnlineService].
- `merge`: Notifications follow a merged entity to the kept one.
- also: `message_receipt_repository`, `mobile`, `notification_events`, `opt_out`, `push_notification_checker`, `push_notification_event_queue`, `queue`, `rate_limit`, `removal`, `repository`, `retention`, `section_settings`, `sns_endpoint`, `user_existence_checker`, `withdrawal`

## Start here

- `src/repository.rs`: the Postgres queries.
- `src/bulk_action.rs`: storage for bulk actions over one user's
  notifications and their per-notification ledger. Every state-changing step
  is one transaction over the action row, the ledger and `user_notification`;
  keep it that way. `user_notification.done_by` is cleared by a trigger on any
  other state change, so new state writers need no change.

## Boundaries

  `kafka`, on by default), Redis, SNS, SES, and SQS.
  `tooling/notification_sandbox`.

## Checks

- `cargo test -p notification_outbound --all-features` (`SQLX_OFFLINE` unset;
  needs local MacroDB and Redis).
- For test edits, also run `RUSTFLAGS=-Dwarnings cargo check -p
  notification_outbound --all-features --tests` against the live schema.
  Ordinary clippy does not compile test-only code, while CI rejects its
  warnings.
