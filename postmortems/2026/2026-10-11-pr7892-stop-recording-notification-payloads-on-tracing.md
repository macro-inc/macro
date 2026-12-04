---
pr: 7892
title: "fix(notification): stop recording notification payloads on tracing spans"
date: 2026-10-11
area: "notification"
crates:
  - "notification"
  - "notification_service"
paths:
  - "crates/notification/src/domain/models/queue_message.rs"
  - "crates/notification/src/domain/service/egress.rs"
  - "services/notification_service/src/api/user_notification.rs"
severity: user-facing
source: backfilled
---

# fix(notification): stop recording notification payloads on tracing spans

[#7892](https://github.com/macro-inc/macro/pull/7892), merged 2026-10-11.

## Symptom

Two related Datadog issues in notification-service:

- **Span export goes over the 4MB gRPC limit.** The `opentelemetry_sdk` batch span processor regularly fails to export with `message larger than max` (batches of roughly 6–7MB against the agent's 4MB limit), about 1.7–2k failures over 14 days. Every span in a failed batch is dropped.
- **PII in error logs and APM.** `failed to deliver notification` error logs and `deliver_notification` spans contain full notification payloads: push and email bodies, subjects, recipient emails, and device endpoint ARNs.

## Root cause

- `NotificationEgressService::deliver_notification` was annotated `#[tracing::instrument(ret, level = Level::INFO, skip(self))]`, so the whole `QueueMessage` was recorded as the `message` span field (Debug format). That field contains the push/email content plus the recipient map with every user's endpoints.
- `rootcause`'s span collector copies span fields into every `Report` created under a span. Each failed push endpoint's report therefore carried another copy of the payload. The `ret` events on `deliver_notification` and `poll_and_deliver` then serialized those reports again. A single fan-out push with a few dead endpoints produced a span batch of roughly payload × failures, and that is how the payload also reached the worker's `failed to deliver notification` error log.
- `to_typed_row` in `services/notification_service` (about 700k spans/day, up to 500 per list request) recorded each full `UserNotificationRow`, including notification metadata, as a span field.

## Fix

- `deliver_notification`: `skip_all` and record only `message_type`. `level = INFO` is dropped because it is the default (CS-22).
- `to_typed_row`: `skip(row)` and record only `notification_id`, so deserialization errors still point at the row.
- Add a `pub(crate)` accessor, `QueueMessage::message_type()`.

I audited every other `#[tracing::instrument]` in `crates/notification` and `services/notification_service`. The rest already skip payloads or only record IDs and entity lists.

Dead APNS endpoints are what multiply the payload copies. Pruning them is handled in a separate PR.

## How it was found

_not recorded_

## Prevention

- A temporary local test (not committed) installed a capturing `tracing` subscriber and sent a 51-recipient iOS push with a ~40KB body and one failing endpoint through `deliver_notification`:
  - `main`: the `deliver_notification` span recorded **48,379 bytes**, including the message body and recipient emails.
  - This branch: **57 bytes** (`message_type="channel_message"`).
- `cargo test -p notification --lib`: 191 passed. Run against a local Postgres with `SQLX_OFFLINE` unset.
- `cargo test -p notification_service`: all passed.
- `just check`: OK.


<div><a href="https://cursor.com/agents/bc-a6467dfc-b920-56b6-83a1-63d553cc244a?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-a6467dfc-b920-56b6-83a1-63d553cc244a&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
