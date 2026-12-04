---
pr: 717
title: "fix(dss): update UserItemAccess for user who shared item"
date: 2025-12-18
area: "dss"
crates: []
paths:
  - "rust/cloud-storage/document_storage_service/src/api/channel/update_channel_share_permission.rs"
severity: user-facing
source: backfilled
---

# fix(dss): update UserItemAccess for user who shared item

[#717](https://github.com/macro-inc/macro/pull/717), merged 2025-12-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

We shouldn't filter out the user who sent the item because they may have shared a public item via a link so it could potentially not be in their user item access.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
