---
pr: 3670
title: "fix(channels): exclude removed participants from channel recipient queries"
date: 2026-06-01
area: "channels"
crates: []
paths:
  - "rust/cloud-storage/.sqlx/query-2ff80f0d8f9b480e0e9068fbb795afdfe2a80bdd764e843e9f07d767b1eea7df.json"
  - "rust/cloud-storage/.sqlx/query-6bb0523c1a1fec5d2d8600d1d18e7156eebd31e6d39dd4b9f6bbb397bd8a5f56.json"
  - "rust/cloud-storage/.sqlx/query-eaeb36fcd2e9915d830eb2cdcefb6ab84c37acac7de5fdd06fefbec94abfe956.json"
  - "rust/cloud-storage/channels/fixtures/channels_repo.sql"
  - "rust/cloud-storage/channels/src/outbound/pg_channels_repo.rs"
  - "rust/cloud-storage/channels/src/outbound/pg_channels_repo/tests.rs"
  - "rust/cloud-storage/channels/src/outbound/pg_side_effect_context.rs"
  - "rust/cloud-storage/channels/src/outbound/pg_side_effect_context/tests.rs"
severity: user-facing
source: enriched
---

# fix(channels): exclude removed participants from channel recipient queries

[#3670](https://github.com/macro-inc/macro/pull/3670), merged 2026-06-01.

## Symptom

Former channel participants could receive realtime events or thread notifications after leaving.

## Root cause

The thread recipient queries could qualify a departed sender through a different active participant's membership row.

## Fix

The channel repository and notification side-effect context match membership to the message sender and require an active membership. The general participant query also filters departed members in SQL.

## How it was found

_not recorded_

## Prevention

`rust/cloud-storage/channels/src/outbound/pg_channels_repo/tests.rs` and `rust/cloud-storage/channels/src/outbound/pg_side_effect_context/tests.rs` verify that departed message senders are excluded from both recipient paths.

## Prior art

None found.
