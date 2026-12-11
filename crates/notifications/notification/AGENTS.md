# notification

Fans a domain event out to in-app realtime, push and email digests, and keeps
per-item, channel, section and agent-session preferences, snoozing and muting.
Who receives a notification: `core/src/service/ingress.rs`; section mute and
channel settings combine only in `channel_delivery`. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Checks

- `cargo test -p notification_core -p notification_inbound -p notification_outbound --all-features` (local MacroDB and Redis).
- Test edits: `RUSTFLAGS=-Dwarnings cargo check -p notification_core -p notification_inbound -p notification_outbound --all-features
  --tests` (clippy skips test-only code; CI rejects its warnings).
- Feature paths: `cargo test -p notification_core --features clear_ios_push --lib`,
  `cargo test -p notification_outbound --features redis-tests digest_batcher` (dev `REDIS_URL`),
  `cargo doc -p notification_core --features docs --no-deps` (digest flow diagram).

## Gotchas

- A new event type naming its recipient directly joins
  `item_preferences::is_direct_mention`, or mentions-only channels stay silent.
  A channel event users should control needs a `ChannelNotificationKind`
  (channel invites deliberately aren't one).
- A `MobilePushPreference` type stays in `notification_service`'s
  `BLOCKABLE_NOTIFICATIONS` and the web `notification-event-catalog.ts`.
- `user_notification` copies the item type, item id and event type; a
  migration rewriting them on `notification` updates both. `create_notification`
  delivers the entity the insert returns (a CRM merge trigger may refile it).
- Features gate most adapters; a missing one drops the module silently. Crates
  on `macrod`'s path use `default-features = false` to keep librdkafka out.
- Ingress records publication only after the queue accepts it; retries keep
  the original ids, recipients and lifecycle state. Team joins recheck current
  owner/admin roles and ingress preferences before enqueueing a pending retry.
- `account_manager_notice` ignores item mutes and channel settings.
- Access-request withdrawals suppress delayed ingress and queued push and
  realtime; keep tombstone checks when changing either boundary.
- Channel join requests count in top-level and channel-feed filters; invites in
  neither. Keep them aligned with the web classifier and
  `notification_inbox`'s `unread_in_chat`.
- A trigger skips stale `calendar_event_join_request` inserts (the missing row
  is nothing to deliver); it reads `requestId` from metadata, so renaming that
  needs a migration.
- `EmailContent` is queued JSON: keep `#[serde(default)]` on optional fields.
  An SES configuration set that doesn't exist fails every send.
- Never record notification payloads on spans. Ingress carries the sender's
  trace context (`src/trace_context.rs`); never forward baggage.
- iOS and Android push payloads gain fields optionally; keep older payloads
  that omit them working.
