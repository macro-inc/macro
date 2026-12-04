---
pr: 875
title: "fix(notifications): use correct name for dm name"
date: 2026-01-09
area: "notifications"
crates: []
paths:
  - "rust/cloud-storage/notification_service/src/notification/send/push/generate.rs"
severity: user-facing
source: backfilled
---

# fix(notifications): use correct name for dm name

[#875](https://github.com/macro-inc/macro/pull/875), merged 2026-01-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`resolve_channel_name` returns a dynamic channel name for the SENDER not the RECIPIENT of the notification.

Because of this Direct Message notifications show up as from the person who receives it not he who sent it.
The name of my DM with Hutch for hutch is Teo. Because for him he is chatting with me. So it sends `channel_name` Teo.

Technically this is also broken for private channels without names (dyanmic name from participants). And is filtering out the name of the `sender` but we can clean that one up later.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
