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
source: backfilled
---

# fix(notif): deserialize

[#836](https://github.com/macro-inc/macro/pull/836), merged 2026-01-07.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

fix this https://us5.datadoghq.com/logs?query=service%3Anotification-service-dev&agg_m=count&agg_m_source=base&agg_t=count&cols=host%2Cservice&event=AwAAAZuZ_ktogzpe-QAAABhBWnVaX2s2MEFBQmJoQ2V0U25IVGV3QUgAAAAkZjE5Yjk5ZmUtNTE3Zi00Y2FjLTk4N2UtOTYyYjY2YzU0MDg0AAAAOw&fromUser=true&messageDisplay=inline&refresh_mode=sliding&storage=hot&stream_sort=desc&viz=stream&from_ts=1767710960004&to_ts=1767711860004&live=true

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
