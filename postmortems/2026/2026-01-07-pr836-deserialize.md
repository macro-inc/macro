---
pr: 836
title: "fix(notif): deserialize"
date: 2026-01-07
area: "notif"
crates: []
paths:
  - "infra/bun.lock"
  - "infra/stacks/cloud-storage-service/index.ts"
  - "rust/cloud-storage/comms/src/outbound/http/user_repo.rs"
  - "rust/cloud-storage/model_notifications/src/metadata.rs"
  - "rust/cloud-storage/soup/src/domain/service.rs"
  - "rust/cloud-storage/soup/src/inbound/axum_router.rs"
severity: user-facing
source: enriched
---

# fix(notif): deserialize

[#836](https://github.com/macro-inc/macro/pull/836), merged 2026-01-07.

## Symptom

A communications lookup error could fail the whole Soup request.

## Root cause

`soup/src/domain/service.rs` used `try_join!` to fetch the main, email, and communications results, so a communications failure aborted the combined fetch.

## Fix

Soup uses an empty iterator when communications fails. The patch also builds the user-name lookup URL using `set_path` in `user_repo.rs` and applies snake-case serialization names in notification `metadata.rs`.

## How it was found

The PR body cites a notification-service log entry.

## Prevention

No new regression test added.

## Prior art

- [#427](https://github.com/macro-inc/macro/pull/427): let Soup return other sources when no email account was linked.
