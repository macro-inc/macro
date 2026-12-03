# notification

## What it is

The notifications feature's hexagonal core. Fans a domain event out to
in-app realtime (WebSocket/Kafka), push (mobile/web), and email digests, and
manages per-item preferences, snoozing, and muting.

## How it works

A domain event arrives via HTTP, the queue worker, or the Kafka listener;
the domain service applies per-user preferences/mute/snooze state, then
dispatches to whichever outbound adapters apply (realtime fan-out, push,
digest email). State transitions and device registration are read back
through the same service.

## Start here

- `src/domain/service.rs` + `src/domain/ports.rs`: the notification policy
  and every port an adapter must implement.
- `src/inbound/http.rs`, `src/inbound/worker.rs`,
  `src/inbound/notification_events_listener.rs`: HTTP routes, the queue
  worker, and the PostgreSQL LISTEN adapter that forwards delete events.
- `src/outbound/`: one file per channel/concern — `fanout_realtime.rs` +
  `kafka_realtime.rs` (live WebSocket fan-out), `mobile.rs` + `sns_endpoint.rs`
  (push), `email.rs` + `digest_batcher.rs` (digest emails; `email.rs`'s
  `SignedUnsubscribeLinks` signs `domain/models/signing.rs` unsubscribe
  placeholders per recipient), `repository.rs`
  (owned Postgres queries), `withdrawal.rs` (durable suppression),
  `item_preferences.rs` (owner-scoped single and atomic bulk snooze/mute, and
  a channel's mentions-only level).
- `domain/channel_settings.rs` + `outbound/channel_settings.rs`: a user's own
  per-channel choice of which channel notification types they receive
  (`ChannelNotificationKind`, one per event type), stored in
  `user_channel_notification_setting`. A channel either follows its sections
  for every type (`disabled_event_types` NULL) or has its own setting for all
  of them, never a mix; `section_mute_override` keeps a channel notifying
  inside muted sections. A kind change or reset also deletes the channel's
  legacy mentions-only row, which these settings replace. Independent of mute
  and snooze.
- `domain/agent_session_settings.rs` + `outbound/agent_session_settings.rs`:
  a user's own per-session choice of which agent session notifications they
  receive (`AgentSessionNotificationKind`: `agent_session_settled`,
  `agent_session_waiting_for_input`, and `ping` when the ping links to the
  session), stored as the kinds turned off in
  `user_agent_session_notification_setting`; a session with everything on
  keeps no row. A write is only for a session the user can see
  (`AgentSessionVisibility` port); any other answers `UnknownSession`, as a
  missing one does. Ingress drops a recipient whose setting turns the kind off
  (`ExclusionReason::DisabledForAgentSession`); it only narrows, since the
  account-level type preference and mute are separate exclusions. A tool
  approval request is a `agent_session_waiting_for_input` notification, so it
  follows that kind.
- `domain/section_settings.rs` + `outbound/section_settings.rs`: a user's own
  settings for Chat sidebar sections (`ChannelSection`: a custom section by
  `channel_label` id, or Favorites, Direct messages, Team channels), stored in
  `user_channel_section_notification_setting`: kinds off, and mute or snooze.
  `channel_delivery` is the one place the rules combine: section mute (all
  holding sections muted, unless the channel overrides it), then the channel's
  own settings when it has them, else any holding section allowing the kind. A section
  without a row allows everything and is unmuted; "All channels" is not a
  section. Which sections hold a channel comes through the
  `ChannelSectionMembershipReader` port, implemented by
  `channel_labels::outbound::section_membership`; ingress without one
  (`NoChannelSections`) applies no section settings.
- `outbound/notification_consumer/health.rs`: periodic per-instance Kafka
  backlog and telemetry-health logs; offsets stay uncommitted.
- `domain/retention.rs` + `outbound/retention.rs`: bounded 30-day cleanup.
- `domain/active_notification_ids.rs` + `outbound/active_notification_ids.rs`:
  the ids of a user's active notifications of known event types (default 100,
  at most 500), for clients that act on a type without reading their feed.
  The service takes the known types from its caller (`NotifEvent::EVENT_TYPES`).
  No index leads with the event type, so a rare type walks the user's active
  (not done, not deleted) notifications, usually through
  `idx_user_notification_user_pending` with a heap check of each row's event
  type, under a 5 s statement timeout; the `notification.active_ids` span records
  `notification.id_count` and `db.statement_timed_out`, and logs a timeout
  once at warn.
- `domain/bulk_action.rs` + `outbound/bulk_action.rs`: marking many of one
  user's notifications done as a stored action with a per-notification
  ledger: chunked, leased, resumable and undoable. The inbox's clear runs on
  it (`crates/notification_inbox`). Every state-changing step is one
  transaction over the action row, the ledger and `user_notification`; keep
  it that way. `user_notification.done_by` is cleared by a trigger on any
  other state change, so new state writers need no change.

## Scope

- Owns: notification creation, read/unread/snooze state transitions,
  per-channel delivery, and device registration.
- Not here: the lifecycle state enum itself and its transition rules →
  `notification_state`.

## Boundaries

- Depends on: `notification_state`, `kafka_util`, `rate_limit`,
  `macro_authorization`.
- Used by: most feature crates that need to notify a user (`properties`,
  `channels`, `reminders`, `teams`, `messages`, `calendar_events`, ...) and
  `services/notification_service`, `services/agent_harness_service`,
  `services/email_service`.

## Recipes

- Add a new delivery channel: a port in `src/domain/ports.rs` → an adapter
  under `src/outbound/` → wire it in the service in `src/domain/service.rs`.
- Add a new notification trigger: `src/inbound/notification_events_listener.rs`
  (or the relevant inbound adapter) → `src/domain/models.rs` for the event
  shape → `src/domain/service.rs`.

## Tool contracts

- AI notification filters expose agent sessions and omit legacy chat categories and entity targets.

## Checks

- `cargo test -p notification --all-features` (`SQLX_OFFLINE` unset; needs local
  MacroDB and Redis).
- For test edits, also run `RUSTFLAGS=-Dwarnings cargo check -p notification
  --all-features --tests` against the live schema. Ordinary clippy does not
  compile test-only code, while CI rejects its warnings.

## Gotchas

- A `user_notification_item_unsubscribe` row with `mentions_only` silences its
  channel for every event type except a direct mention
  (`item_preferences::is_direct_mention`, today `channel_mention`). Ingress
  drops the recipient before the notification row and queue messages exist,
  so web, push and unread state agree. A new event type that names its
  recipient directly must be added to `is_direct_mention`, or mentions-only
  channels stay silent for it. Mute and snooze writes clear the flag.

- Ingress drops a channel notification's recipient whose
  `user_channel_notification_setting` turns that event type off
  (`ExclusionReason::DisabledForChannel`), alongside mute and the global type
  preferences. A new channel event type users should control needs a
  `ChannelNotificationKind` variant; channel invites are deliberately not one.
  A notification decided by another kind's setting names it with
  `with_channel_settings_kind`: a document mention follows its message's
  kind, top-level outside a thread and thread reply inside one.
- A channel message or reply leaves the users it @mentions out of its own
  recipients; the producer names them with `with_mention_fallback`, and
  ingress adds back each one whose channel settings turn mentions off, so
  they still hear about the message. Ingress resolves section membership only
  for recipients that have section settings, and never for channel invites.
  The `notification.filter_recipients` span records the fallback, exclusion
  and section-muted counts.

- A notification whose `NotificationExtIos::mobile_push_preference` names a
  `MobilePushPreference` (WhatsApp chat messages: `whatsapp-mobile-notification`)
  skips mobile push, iOS and Android alike, for recipients who disabled that
  type; ingress drops them from the push targets only, so the inbox row and
  desktop delivery are unchanged. Like `mobile_push_exclusions`, a dropped
  push also drops its email digest fallback. The preference type must stay in
  the service's `BLOCKABLE_NOTIFICATIONS` and the web
  `notification-event-catalog.ts`.

- `user_notification` carries copies of its notification's `event_item_type`,
  `event_item_id` and `notification_event_type`. Entity reads find a viewer's
  rows through `idx_user_notification_viewer_entity` on those copies, and an
  entity read's event-type filter reads the copied type from that index, so a row
  inserted without them never matches an entity read or mark-seen, and a
  migration that rewrites those `notification` columns must update
  `user_notification` too. A notification's entity changes after insert only
  when a CRM merge files a retired company's or contact's notifications under
  the record that stays (`outbound/merge.rs`, on the merge's transaction), and
  it moves the copies with them. One inserted later, or while the merge
  commits, is filed there by the `crm_notification_surviving_record` insert
  trigger, which locks the record `FOR KEY SHARE` and so waits for a merge
  holding it; `create_notification` copies and delivers the entity the insert
  returns, never the request's.
- Feature flags gate most adapters (`axum`, `ai_tool`, `clear_ios_push`,
  `schema`, and the default `kafka` for the Kafka publishers and consumer); building without the feature a caller needs silently drops the
  module instead of failing loudly — check `Cargo.toml` before assuming an
  adapter is compiled in.
- Ingress records publication completion only after the queue accepts the
  notification. Retries preserve original IDs, recipients, and lifecycle state.
- Access-request withdrawals suppress delayed ingress and queued push/realtime
  delivery; keep tombstone checks when changing either delivery boundary.
- Channel join requests count in both top-level and channel-feed notification
  filters; keep these filters aligned with the web notification classifier.
  Channel invites count in neither: the notifications inbox lists an invite, but
  it never makes a channel unread. Chat's dot in the app rail follows the
  top-level filter through `notification_inbox`'s `unread_in_chat`; change them
  together.
- A `calendar_event_join_request` insert is skipped by a `notification` trigger
  when its event has gone or been cancelled or its request is no longer pending,
  since queued ingress can run after that cleanup. `create_notification` reads
  the skipped insert, which returns no row, as nothing to deliver; keep it so.
  The triggers read `requestId` from the stored metadata, so renaming that field
  needs a migration.
- Crates on `macrod`'s dependency path (`teams`, `model_notifications`,
  `invite_email`) take this crate with `default-features = false`, which keeps
  librdkafka out of the self-hosted daemon; keep it that way.
- Independent Kafka consumers have no durable group lag. Health logs distinguish
  stale/unknown measurements from zero; they are not client-delivery ACKs.
- `EmailContent` is queued as JSON, so its optional `text`, `from_name` and
  `reply_to` carry `#[serde(default)]`. `EmailAdapter` turns `from_name` into an
  `"<name> (via Macro)"` display name on Macro's own From address (quoted when
  ASCII, RFC 2047 encoded otherwise) and sends `text` as the plain-text part.
  Unsubscribe placeholders are signed in the HTML `body` only.
- `EmailAdapter` takes an optional SES configuration set; with one, every send
  uses it and carries a `notification_type` message tag. A set name that does
  not exist in SES fails every send, so create the set before configuring it.
- Notification payloads must not be logged on tracing spans (see the
  `fix(notification): stop recording notification payloads` history).
- Android call pushes carry W3C trace context inside their existing JSON offer;
  keep propagation in the outbound SNS adapter, with no baggage or payload logging.
- Ingress queue messages carry the sender's `traceparent`/`tracestate`
  (`IngressQueueMessage.trace_context`, `src/trace_context.rs`); the worker's
  `notification.ingress.process` span links to it, keeping its own parent.
  Never forward baggage or put payloads on that span.
- iOS egress binds `recipientId` to each receiving account; channel pushes carry
  an optional typed `navigation` destination, with `threadId: null` for a root
  message. Preserve older payloads that omit these fields.

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/observability.md`
