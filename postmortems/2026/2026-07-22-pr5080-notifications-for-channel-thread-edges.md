---
pr: 5080
title: "fix notifications for channel thread edges"
date: 2026-07-22
area: "unknown"
crates:
  - "notification"
paths:
  - "crates/notification/src/outbound/repository.rs"
  - "crates/notification/src/outbound/repository/test.rs"
severity: user-facing
source: enriched
---

# fix notifications for channel thread edges

[#5080](https://github.com/macro-inc/macro/pull/5080), merged 2026-07-22.

## Symptom

Channel thread lookups could omit linked notifications.

## Root cause

The notification repository filtered by the primary associated entity without matching the secondary association used by `ChannelThread`.

## Fix

`crates/notification/src/outbound/repository.rs` checks secondary associations in the entity query and when matching rows back to requests. Batch lookups can return the notification under its channel thread.

## How it was found

_not recorded_

## Prevention

`test_get_entity_notifications_batch_matches_channel_thread_secondary_entity` in `crates/notification/src/outbound/repository/test.rs` exercises the secondary association.

## Prior art

None found.
