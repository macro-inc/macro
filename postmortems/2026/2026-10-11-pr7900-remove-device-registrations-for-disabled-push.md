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
source: enriched
---

# fix(notification): remove device registrations for disabled push endpoints

[#7900](https://github.com/macro-inc/macro/pull/7900), merged 2026-10-11.

## Symptom

Disabled or deleted push endpoints kept receiving attempted SNS publishes, and endpoint
deletion events failed to deserialize.

## Root cause

Immediate SNS endpoint rejections never entered the asynchronous delivery failure
cleanup path. `SnsPushNotificationEvent` also required a message ID that endpoint
deletion events do not carry.

## Fix

`crates/notification/src/outbound/mobile.rs` classifies unavailable endpoints and egress
removes their registrations. `domain/models/push_notification_event.rs` makes the
message ID optional, so deletion events parse and digest bookkeeping runs only when an
ID is supplied.

## How it was found

Production logs showed repeated disabled and missing endpoint failures, plus
deserialization errors for missing `MessageId`.

## Prevention

`crates/notification/src/outbound/mobile/test.rs` covers SNS error classification. The
notification egress, push-event worker, and
`domain/service/push_notification_event/test.rs` tests cover registration cleanup and
optional message IDs.

## Prior art

None found.
