---
pr: 5115
title: "fix(support): don't notify jt"
date: 2026-07-23
area: "support"
crates:
  - "authentication_service"
paths:
  - "services/authentication_service/src/service/user/support_channel_welcome.rs"
  - "services/authentication_service/src/service/user/support_channel_welcome/test.rs"
severity: user-facing
source: enriched
---

# fix(support): don't notify jt

[#5115](https://github.com/macro-inc/macro/pull/5115), merged 2026-07-23.

## Symptom

Support-channel welcome messages notified existing teammates along with the new user.

## Root cause

`support_channel_welcome.rs` included the existing teammates in the structured mention list used for notification delivery.

## Fix

`services/authentication_service/src/service/user/support_channel_welcome.rs` keeps those teammates in the visible welcome copy but includes only the new user in structured mentions. This limits mention notifications to the new user.

## How it was found

_not recorded_

## Prevention

`services/authentication_service/src/service/user/support_channel_welcome/test.rs` asserts that the new user is the only structured mention.

## Prior art

- [#5112](https://github.com/macro-inc/macro/pull/5112): Earlier fix wiring up support-channel notifications from the authentication service.
