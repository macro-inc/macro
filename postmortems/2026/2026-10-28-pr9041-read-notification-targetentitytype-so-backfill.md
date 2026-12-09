---
pr: 9041
title: "fix(soup-cache): read notification targetEntityType so backfill pages complete"
date: 2026-10-28
area: "soup-cache"
crates:
  - "soup_filter_cache_adapter"
paths:
  - "crates/soup_filter_cache_adapter/src/notifications.rs"
  - "crates/soup_filter_cache_adapter/src/notifications/test.rs"
  - "crates/soup_filter_cache_adapter/src/notifications/test/target_type.rs"
severity: user-facing
source: enriched
---

# fix(soup-cache): read notification targetEntityType so backfill pages complete

[#9041](https://github.com/macro-inc/macro/pull/9041), merged 2026-10-28.

## Symptom

Soup backfill pages failed as incomplete, and cached notification updates could miss their parent entity.

## Root cause

The cache stored the schema field `targetEntityType`, while snapshot and association readers expected the GraphQL alias `entityType`.

## Fix

In `soup_filter_cache_adapter/src/notifications.rs`, both readers prefer the canonical type and fall back to the legacy alias. The cached projection can recognize notification parents again.

## How it was found

Production logs showed repeated incomplete required cache projection errors.

## Prevention

`notifications/test/target_type.rs` covers canonical and legacy type selections.

## Prior art

- [#8536](https://github.com/macro-inc/macro/pull/8536): Changed the notification selection to alias `targetEntityType` as `entityType`.
