---
pr: 8361
title: "fix(favorites): use get_entity_permission for channel favorites"
date: 2026-10-20
area: "favorites"
crates:
  - "entity_access"
paths:
  - "crates/entity_access/src/inbound/axum_extractors/entity_body.rs"
  - "crates/entity_access/src/inbound/axum_extractors/entity_body/test.rs"
severity: user-facing
source: enriched
---

# fix(favorites): use get_entity_permission for channel favorites

[#8361](https://github.com/macro-inc/macro/pull/8361), merged 2026-10-20.

## Symptom

Favoriting a channel could fail for a user whose access came through organizational membership.

## Root cause

The favorites request extractor used the generic channel membership lookup, which only checked explicit participants.

## Fix

For channels, use `get_entity_permission` with the caller's organization in `crates/entity_access/src/inbound/axum_extractors/entity_body.rs`. The check now follows the same role rules as other channel operations.

## How it was found

_not recorded_

## Prevention

Update the expected channel access path in `crates/entity_access/src/inbound/axum_extractors/entity_body/test.rs`.

## Prior art

None found.
