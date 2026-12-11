---
pr: 1091
title: "fix(notifications): keep realtime notification subscriptions through a burst of status updates"
date: 2026-12-11
area: "notifications"
crates:
  - "notification"
paths:
  - "crates/notifications/notification/core/src/service/realtime.rs"
  - "crates/notifications/notification/core/src/service/realtime/test.rs"
  - "postmortems/2026/2026-12-11-pr1091-keep-realtime-notification-subscriptions-through-a-burst-of-status-updates.md"
severity: user-facing
source: written
---

# fix(notifications): keep realtime notification subscriptions through a burst of status updates

[#1091](https://github.com/macro-inc/macro-internal/pull/1091).

## Symptom

Desktop (web) notifications stopped arriving while phone push kept working.
Web telemetry showed "notification subscription closed because the client was
too slow" errors.

## Root cause

Marking notifications seen or done publishes one `Updated` per changed
notification, in a tight loop, into a per-user broadcast of 64 and a
per-subscriber mpsc of 16 filled with `try_send`. Any batch over 16 filled the
mpsc before the GraphQL stream drained it (`SlowConsumer`; over 64,
`Lagging`), so every subscription the user had ended on an ordinary action.
The buffers were sized for a trickle of new notifications, not for status
bursts.

## Fix

Raise the notification realtime broadcast and subscriber buffers to 1024, above
the 500 notifications the client marks at a time. The shared broadcast crate's
slow-consumer semantics are unchanged.

## How it was found

User report, then code reading of the status-update path and the broadcast
crate, matched against the web telemetry error.

## Prevention

`keeps_subscription_through_status_update_burst` publishes a 500-update batch
and a following new notification and checks the subscriber gets all of them
without a slow-consumer or lagging exit; it fails on the old sizes. Any
realtime stream that publishes per-item batches has to size its buffers (or
collapse the batch) for the largest batch.

## Prior art

- The activity feed hit the same overflow and collapses a batch larger than the
  subscriber buffer into one invalidation
  (`crates/search/feeds/activity/core/src/realtime.rs`).
- [#681](https://github.com/macro-inc/macro-internal/pull/681) makes the web
  client reattach a subscription the server ended on an open socket.
