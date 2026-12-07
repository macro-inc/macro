---
name: pattern-notifications
description: "How a domain tells people something here — a NotifEvent kind in model_notifications, planned by a pure domain function, sent through a domain port whose adapter calls NotificationIngress, and fanned out by the notification crate to the inbox, realtime, push and the email digest. Load before adding or changing a notification kind, its audience, its push banner, a preference or mute rule, or a new producer of notifications."
---

# Notifications pattern

A notification kind is one `NotifEvent` variant (`model_notifications`). The
owning domain decides *whether* and *to whom*. It sends a
`SendNotificationRequest` to `NotificationIngress` over the ingress SQS queue.
`notification` (hosted by `notification_service`) then applies preferences,
mute, snooze and channel settings, writes rows, and fans out to realtime,
push and the email digest. The producer never writes notification rows or
pushes itself. Steps and every registration point are in
[add-notification-kind.md](../../../docs/guides/add-notification-kind.md);
mute, snooze and per-channel rules are in
[`notification`'s AGENTS.md](../../../crates/notifications/notification/AGENTS.md).

## Role model

`agent_harness`'s agent-session notifications:
`crates/ai/sessions/agent_harness/core/src/notifications.rs` (planner) and
`outbound/src/notifications.rs` (adapter). It is the model because it is the
cleanest split:
- a pure planner from one domain fact to `PlannedNotification`s, with a
  who-hears-what table in its doc comment and tests for every audience rule;
- UUIDv5 ids derived from what the notification is about, so a republished
  fact is a no-op;
- a domain port (`AgentSessionNotifier`) and a thin adapter over
  `NotificationIngress` that logs and drops a failed enqueue.

For a kind with push and realtime on an existing entity, also read
`channels`' `outbound/notification_sender.rs` (`ChannelMessageReaction`).

Anti-examples: `github`, `call` and `teams` hold `NotificationIngress` in the
domain service and build requests inline, with no port and no planner.
`github` also filters the actor out by hand, and its kinds need a hand-kept
list in `notification` (`GITHUB_EVENT_TYPES_SQL`). Don't copy that shape.

## How we do it

- **Kind.** `<Name>Metadata` in `model_notifications/src/metadata/`, camelCase
  serde, every field documented. Carry what a client needs to render and
  navigate without another fetch, and nothing you wouldn't put in a push
  banner. Fields added after the first deploy are `Option` or
  `#[serde(default)]`.
- **Register** the variant at the **end** of `define_notif_event!`. Order
  feeds generated union member names.
- **Text.** `NotificationTitle` is the push banner, the Android notification
  and the digest preview. Push kinds implement `NotificationExtIos` with a
  deliberate `collapse_key`. Android derives from the APNS payload.
- **Plan in the domain.** A pure function from the fact to notifications.
  Recipients are people who can open the entity now, computed from live data
  ([pattern-permissions](../pattern-permissions/SKILL.md)). Emit nothing for a
  no-op change, or when another path already notifies the same people.
- **Send through a port.** The adapter builds
  `SendNotificationRequestBuilder { .. }.into_request()` (or
  `into_request_with_id` for event-driven producers), adding `.with_apns()`
  and `.with_conn_gateway()` as needed. The composition root builds
  `SqsNotificationIngress` over `macro_queues::NotificationIngressQueue`
  ([pattern-queues](../pattern-queues/SKILL.md)); the infra stack grants
  `sqs:SendMessage` on it.
- **Decide two lists by hand:** `BLOCKABLE_NOTIFICATIONS` in
  `notification_service` (must match the web `NOTIFICATION_EVENT_GROUPS`) and
  the category filter in `notification/outbound/src/repository.rs`.
- **Surfaces.** GraphQL union member in `graphql_notification`
  ([pattern-graphql](../pattern-graphql/SKILL.md)), a row placement in
  `notification_inbox`'s `place_event`, and the web matches on
  `notification_metadata.tag`.
- **A kind on a new entity type** needs the entity side first
  ([pattern-entity](../pattern-entity/SKILL.md)).

## Rules

- [Observability](../../rules/observability.md): `skip_all` with ids and the
  type name; never a payload on a span or in a log. Ingress queue messages
  carry `traceparent`.
- FE-35 and ast-grep `ts-exhaustive-boundary-fallback`: web matches on the tag
  fall back for kinds a newer backend sends.
- CODING.md Correctness: producers are idempotent on the notification id.

## Gotchas

- Set `sender_id` to the acting Macro user and ingress drops them from
  recipients. A non-user actor (GitHub login, bot) must be filtered by you.
- A UUIDv5 id missing a distinguishing component silently swallows the second
  notification.
- Push banners render in the **producing** service, so a `format_title`
  change reaches phones only when that producer redeploys.
- Readers skip rows they can't decode, but a single `GET` by id and the DSS
  realtime consumer reject them. Ship the variant before any producer emits it.
- Renaming a kind needs a `#[serde(alias)]` and a data migration of
  `notification_event_type`.
- A new event type that names its recipient directly must join
  `is_direct_mention`, or mentions-only channels stay silent for it.
- Crates on `macrod`'s path take `notification` with `default-features = false`.

## Test

Planner: table tests over every audience rule against a hand-written fake
port ([pattern-testing](../pattern-testing/SKILL.md)). Title and body cases in
`model_notifications/src/metadata/test.rs`; a `to_typed_row_<name>` case in
`notification_service`. Then `cargo test -p model_notifications -p
notification_service -p graphql_notification -p <producer>`, regenerate SDL
and clients, and trigger it on a local stack. Check the inbox row, the click
target, the live update in a second tab and the settings toggle, and find the
ingress → egress trace ([pattern-observability](../pattern-observability/SKILL.md)).
