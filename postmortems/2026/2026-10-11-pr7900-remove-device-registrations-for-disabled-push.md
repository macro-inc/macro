---
pr: 7900
title: "fix(notification): remove device registrations for disabled push endpoints"
date: 2026-10-11
area: "notification"
crates:
  - "notification"
paths:
  - "crates/notification/src/domain/models/mobile.rs"
  - "crates/notification/src/domain/models/push_notification_event.rs"
  - "crates/notification/src/domain/service/egress.rs"
  - "crates/notification/src/domain/service/push_notification_event.rs"
  - "crates/notification/src/domain/service/push_notification_event/test.rs"
  - "crates/notification/src/domain/service/test.rs"
  - "crates/notification/src/inbound/push_notification_event_worker/test.rs"
  - "crates/notification/src/outbound/mobile.rs"
  - "crates/notification/src/outbound/mobile/test.rs"
severity: user-facing
source: backfilled
---

# fix(notification): remove device registrations for disabled push endpoints

[#7900](https://github.com/macro-inc/macro/pull/7900), merged 2026-10-11.

## Symptom

notification-service keeps sending pushes to dead APNS endpoints. Over the last 14 days in prod:

- About 10k SNS publish failures with `EndpointDisabledException`. These come from 17 endpoints, each retried roughly 580 times.
- About 2.2k failures with `InvalidParameterException: ... No endpoint found for the target arn specified`.
- The worker logs each failure as `failed to deliver notification` (7.7k error logs).
- 420 `failed to deserialize push notification event` errors, all ``missing field `MessageId` ``.

## Root cause

1. **Synchronous rejections are ignored.** When SNS has disabled or deleted an endpoint, `Publish` fails immediately with `EndpointDisabledException`, `NotFoundException`, or `InvalidParameterException ("No endpoint found")`. SNS does not emit a `DeliveryFailure` platform event for these, so the existing cleanup path in `PushNotificationEventService` never runs. The registration stays in `notification_user_device_registration` and is retried on every notification.
2. **`EndpointDeleted` events can't be parsed.** `SnsPushNotificationEvent.message_id` was required, but only `DeliveryFailure` events carry `MessageId`. Infra subscribes this queue only to `DeliveryFailure` and `EndpointDeleted`. Every `EndpointDeleted` event failed to deserialize, was retried 5× at 30-second intervals, and was then dropped from the queue, so its registration was never removed.

## Fix

- `outbound/mobile.rs`: when SNS reports the endpoint itself as unavailable, the error report gets a domain context, `PushEndpointUnavailable`. That covers `EndpointDisabled`, `NotFound`, and `InvalidParameter` whose message contains "No endpoint found". Message-level `InvalidParameter` errors (for example "Notification is too long", seen in prod) and `PlatformApplicationDisabled` are deliberately **not** tagged, so a payload or platform problem can never wipe out registrations.
- `egress.rs` (`deliver_mobile`): for each endpoint result with that context, call `NotificationRepository::delete_device_by_endpoint`. The delivery result itself is unchanged, so the digest-email fallback and SQS deletion logic behave exactly as before. A failed delete is only logged as a warning.
- `SnsPushNotificationEvent.message_id` becomes `Option<MessageId>`. The digest failure state machine is only called when an ID is present.

Only the DB registration is removed; the SNS endpoint is left in place. That matches the `EndpointDeleted` path. If the device re-registers the same token, `register_device` gets the existing endpoint back from `CreatePlatformEndpoint` and re-enables it.

Separately, [#7892](https://github.com/macro-inc/macro/pull/7892) removes the notification payloads (PII) that were attached to these error logs and spans.

## How it was found

_not recorded_

## Prevention

- New tests:
  - SNS error classification: disabled, not-found, and "No endpoint found" are unavailable; "Notification is too long" and platform-disabled are not.
  - Egress removes only the disabled endpoint's registration, not one with a generic failure. Confirmed this test fails with the `egress.rs` change reverted.
  - The worker processes and deletes an `EndpointDeleted` body that has no `MessageId`.
  - A `DeliveryFailure` without an ID skips the digest state machine.
- `cargo test -p notification --lib`: 196 passed. Run against a local Postgres with `SQLX_OFFLINE` unset.
- `just check`: OK. `cargo clippy -p notification -p notification_service --tests`: no new warnings.


<div><a href="https://cursor.com/agents/bc-a6467dfc-b920-56b6-83a1-63d553cc244a?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-a6467dfc-b920-56b6-83a1-63d553cc244a&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
