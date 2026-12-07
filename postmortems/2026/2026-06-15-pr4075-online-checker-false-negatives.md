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
source: enriched
---

# fix(notif): online checker false negatives

[#4075](https://github.com/macro-inc/macro/pull/4075), merged 2026-06-15.

## Symptom

The notification offline checker returned false negatives for users' last-online timestamps.

## Root cause

The notification service read last-online data from a different Redis instance than the connection gateway wrote to.

## Fix

Read the connection gateway Redis URL from its stack output in `infra/stacks/notification-service/index.ts` and use it for last-online lookups. Convert the notification service configuration to `macro_config`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
