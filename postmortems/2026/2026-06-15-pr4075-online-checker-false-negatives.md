---
pr: 4075
title: "fix(notif): online checker false negatives"
date: 2026-06-15
area: "notif"
crates: []
paths:
  - ".github/workspace-dep-closures.json"
  - "infra/stacks/notification-service/index.ts"
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/authentication_service/src/config.rs"
  - "rust/cloud-storage/convert_service/src/config.rs"
  - "rust/cloud-storage/justfile"
  - "rust/cloud-storage/macro_config/src/lib.rs"
  - "rust/cloud-storage/macro_env_var/src/lib.rs"
  - "rust/cloud-storage/notification_service/Cargo.toml"
  - "rust/cloud-storage/notification_service/src/config.rs"
  - "rust/cloud-storage/notification_service/src/env.rs"
  - "rust/cloud-storage/notification_service/src/main.rs"
severity: user-facing
source: backfilled
---

# fix(notif): online checker false negatives

[#4075](https://github.com/macro-inc/macro/pull/4075), merged 2026-06-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The offline checker was reporting false negatives for last online time because it was reading from the wrong redis URL.

This pr adjusts the redis url to read from the same instance that is being written to, and moves the notification_service to use the macro_config paradigm.


- **Route notification last-online checks to connection gateway Redis**
- **Migrate notification service config to macro_config**

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
