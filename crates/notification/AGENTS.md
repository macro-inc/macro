# notification

## What it is

The Notifications feature's hexagonal core: fans a domain event out to in-app
realtime (WebSocket/Kafka), push (mobile/web) and email digests, and manages
per-item, per-channel, per-section and per-agent-session preferences, snoozing
and muting.

## Start here

- `src/domain/service.rs` + `src/domain/ports.rs`: notification policy and every
  port; `src/domain/service/ingress.rs`: who receives a notification.
- `src/inbound/http.rs`, `src/inbound/worker.rs`,
  `src/inbound/notification_events_listener.rs`: HTTP, the queue worker, and the
  Postgres `LISTEN` adapter.
- `src/outbound/`: one file per channel or concern (realtime fan-out, push,
  digest email, preferences, withdrawals, retention).
- `src/domain/section_settings.rs`: `channel_delivery`, the one place section
  mute, channel settings and section settings combine.
- `src/domain/bulk_action.rs`: leased, resumable, undoable mark-done actions.

## Scope

- Owns: notification creation, read/unread/snooze state, per-channel delivery,
  device registration.
- Not here: the lifecycle state enum and its transitions → `notification_state`;
  the inbox views → `crates/notification_inbox`.

## Boundaries

- Depends on: `notification_state`, `kafka_util`, `rate_limit`,
  `macro_authorization`.
- Used by: most feature crates that notify users, `services/notification_service`,
  `services/agent_harness_service`, `services/email_service`.

## Recipes

- Add a delivery channel: port in `src/domain/ports.rs` → adapter under
  `src/outbound/` → wire it in `src/domain/service.rs`.
- Add a trigger: inbound adapter → `src/domain/models.rs` → `src/domain/service.rs`.

## Checks

- `cargo test -p notification --all-features` (`SQLX_OFFLINE` unset; local
  MacroDB and Redis).
- For test edits: `RUSTFLAGS=-Dwarnings cargo check -p notification
  --all-features --tests` (clippy skips test-only code; CI rejects its warnings).

## Gotchas

- A new event type that names its recipient directly must join
  `item_preferences::is_direct_mention`, or mentions-only channels stay silent.
- A new channel event type users should control needs a
  `ChannelNotificationKind` variant; channel invites deliberately aren't one.
- A `MobilePushPreference` type must stay in `notification_service`'s
  `BLOCKABLE_NOTIFICATIONS` and the web `notification-event-catalog.ts`.
- `user_notification` copies `event_item_type`, `event_item_id` and
  `notification_event_type`; entity reads use those copies, so a migration that
  rewrites them on `notification` must update `user_notification` too.
  `create_notification` delivers the entity the insert returns (a CRM merge
  trigger may refile it), never the request's.
- Feature flags gate most adapters (`axum`, `ai_tool`, `clear_ios_push`,
  `schema`, default `kafka`); a missing feature drops the module silently.
  Crates on `macrod`'s path use `default-features = false` to keep librdkafka out.
- Ingress records publication only after the queue accepts it; retries keep the
  original ids, recipients and lifecycle state.
- Access-request withdrawals suppress delayed ingress and queued push/realtime;
  keep tombstone checks when changing either boundary.
- Channel join requests count in both top-level and channel-feed filters;
  invites count in neither. Keep them aligned with the web classifier and
  `notification_inbox`'s `unread_in_chat`.
- A `notification` trigger skips stale `calendar_event_join_request` inserts;
  `create_notification` treats the missing row as nothing to deliver. The
  trigger reads `requestId` from metadata, so renaming it needs a migration.
- `EmailContent` is queued JSON: keep `#[serde(default)]` on optional fields. An
  SES configuration set that doesn't exist fails every send.
- Never record notification payloads on spans. Ingress messages carry the
  sender's trace context (`src/trace_context.rs`); never forward baggage.
- iOS and Android push payloads gain fields optionally; keep older payloads
  that omit them working.

## Related

- Rules: `.agents/rules/rust/architecture.md` · `.agents/rules/observability.md`
