---
pr: 2467
title: "fix(notif): conn gateway timestamps"
date: 2026-04-09
area: "notif"
crates: []
paths:
  - "rust/cloud-storage/notification/src/domain/models/queue_message.rs"
  - "rust/cloud-storage/notification/src/domain/service/ingress.rs"
severity: user-facing
source: enriched
---

# fix(notif): conn gateway timestamps

[#2467](https://github.com/macro-inc/macro/pull/2467), merged 2026-04-09.

## Symptom

Notifications sent to Connection Gateway could lack the timestamps the database assigned.

## Root cause

In `notification/src/domain/service/ingress.rs`, the queue messages received delivery state decisions but were published without timestamps from the database records.

## Fix

Ingress reads `created_at` and `updated_at` from the saved notification. A helper in `notification/src/domain/models/queue_message.rs` applies those timestamps to the gateway message content before publication.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
