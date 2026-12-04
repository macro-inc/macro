---
pr: 717
title: "fix(dss): update UserItemAccess for user who shared item"
date: 2025-12-18
area: "dss"
crates: []
paths:
  - "rust/cloud-storage/document_storage_service/src/api/channel/update_channel_share_permission.rs"
severity: user-facing
source: enriched
---

# fix(dss): update UserItemAccess for user who shared item

[#717](https://github.com/macro-inc/macro/pull/717), merged 2025-12-18.

## Symptom

A channel participant who shared a public item by link could be left without a per-item access record after the share permission update.

## Root cause

The handler in `rust/cloud-storage/document_storage_service/src/api/channel/update_channel_share_permission.rs` excluded the sharing user from the participants selected for access updates.

## Fix

Select participants using their `left_at` field in the share permission handler. This includes the sender when still in the channel and excludes departed participants.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
