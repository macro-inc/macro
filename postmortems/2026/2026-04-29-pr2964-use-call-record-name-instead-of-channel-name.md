---
pr: 2964
title: "fix(search): use call record name instead of channel name"
date: 2026-04-29
area: "search"
crates: []
paths:
  - "js/app/packages/entity/src/components/CallChannelName.tsx"
  - "js/app/packages/entity/src/components/CallRecordName.tsx"
  - "js/app/packages/entity/src/composed/list-entity/call.tsx"
  - "js/app/packages/queries/soup/transform-utils.ts"
  - "rust/cloud-storage/.sqlx/query-4103298cf62438b69d534ac4092423b210d7bcf2202ca38480fd7ce026977166.json"
  - "rust/cloud-storage/.sqlx/query-5945da24df02edef42222564bd97f153d87be6e876568063a7bdb183c41a01e9.json"
  - "rust/cloud-storage/.sqlx/query-6ca02c6511b3279813710cb93a275d215c3edeb60072739f71e5e7324772349c.json"
  - "rust/cloud-storage/.sqlx/query-80ec8203f3090c1d40c0c782808e4a2bfbc92a06c2c37ab8a8e243f54eb93d03.json"
  - "rust/cloud-storage/.sqlx/query-940e7b0eb134ebfeff080733ed64ee795af7afc2cf14a910b0baf5838c4284e6.json"
  - "rust/cloud-storage/.sqlx/query-c5d7f14d70f0de5fd07ae24e50441f5a5dd574ae4492f2adebd98021dbaab771.json"
  - "rust/cloud-storage/.sqlx/query-f4f6aabb3ebbf6f8d2361b1cf8a63948bd3b0becdfdd21d780a08ffa05b2b963.json"
  - "rust/cloud-storage/Cargo.lock"
  - "rust/cloud-storage/call/Cargo.toml"
  - "rust/cloud-storage/call/src/domain/channel_name.rs"
  - "rust/cloud-storage/call/src/domain/mod.rs"
  - "rust/cloud-storage/call/src/outbound/pg_call_repo.rs"
  - "rust/cloud-storage/comms/src/outbound/postgres.rs"
  - "rust/cloud-storage/comms/src/outbound/postgres/channel_name.rs"
  - "rust/cloud-storage/macro_db_client/src/call_record/get.rs"
  - "rust/cloud-storage/search_service/Cargo.toml"
  - "rust/cloud-storage/search_service/src/api/search/call_record.rs"
severity: user-facing
source: backfilled
---

# fix(search): use call record name instead of channel name

[#2964](https://github.com/macro-inc/macro/pull/2964), merged 2026-04-29.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Search now uses the call record's `custom_name` for the call name and the resolved channel name (via the canonical resolver in `comms::outbound::postgres::channel_name`) for the channel-name fallback, so renamed calls and DM/unnamed-private channels render correctly. Lifts `batch_resolve_channel_names` out of `call`'s repo into `comms` so the call repo and search enrichment share one source of truth.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
