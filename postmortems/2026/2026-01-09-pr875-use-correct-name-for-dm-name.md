---
pr: 875
title: "fix(notifications): use correct name for dm name"
date: 2026-01-09
area: "notifications"
crates: []
paths:
  - "rust/cloud-storage/notification_service/src/notification/send/push/generate.rs"
severity: user-facing
source: enriched
---

# fix(notifications): use correct name for dm name

[#875](https://github.com/macro-inc/macro/pull/875), merged 2026-01-09.

## Symptom

Direct-message pushes could show the recipient's own name as the sender.

## Root cause

In `notification_service/src/notification/send/push/generate.rs`, the direct-message title used `channel_name`, which was resolved relative to the sending user.

## Fix

Use the sender's address local part in direct-message titles. Build mention titles by channel type and omit the channel name for direct-message mentions.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
