---
pr: 5453
title: "fix(channel_bot): notify all channel members on response"
date: 2026-08-05
area: "channel_bot"
crates:
  - "channels"
paths:
  - "crates/channels/src/domain/models.rs"
  - "crates/channels/src/domain/service.rs"
  - "crates/channels/src/domain/service/test.rs"
severity: user-facing
source: backfilled
---

# fix(channel_bot): notify all channel members on response

[#5453](https://github.com/macro-inc/macro/pull/5453), merged 2026-08-05.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- We were only broadcasted the message update to thread participants, not channel participants.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
