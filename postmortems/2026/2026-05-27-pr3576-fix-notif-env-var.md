---
pr: 3576
title: "fix(dss): fix notif env var"
date: 2026-05-27
area: "dss"
crates: []
paths:
  - "rust/cloud-storage/document_storage_service/src/config.rs"
  - "rust/cloud-storage/document_storage_service/src/main.rs"
severity: user-facing
source: enriched
---

# fix(dss): fix notif env var

[#3576](https://github.com/macro-inc/macro/pull/3576), merged 2026-05-27.

## Symptom

Document storage could read the wrong notification queue setting at startup.

## Root cause

The queue adapter in `document_storage_service/src/main.rs` used a separate `notification_ingress_queue` setting.

## Fix

Initialize the adapter with `notification_queue`. Remove the redundant ingress queue environment declaration from `config.rs`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
