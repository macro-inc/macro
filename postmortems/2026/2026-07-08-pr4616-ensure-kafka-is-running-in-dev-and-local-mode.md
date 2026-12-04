---
pr: 4616
title: "fix(local): ensure kafka is running in dev and local mode"
date: 2026-07-08
area: "local"
crates: []
paths:
  - "rust/cloud-storage/tools/xtask/crates/xtask_local/src/local/mod.rs"
severity: user-facing
source: enriched
---

# fix(local): ensure kafka is running in dev and local mode

[#4616](https://github.com/macro-inc/macro/pull/4616), merged 2026-07-08.

## Symptom

Kafka was missing when bringing up the reduced development infrastructure stack.

## Root cause

`bring_up_infra` listed Redis and LocalStack in its explicit service selection and
omitted Kafka.

## Fix

`rust/cloud-storage/tools/xtask/crates/xtask_local/src/local/mod.rs` adds Kafka to the
selected services. The local infrastructure startup now includes the broker.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
