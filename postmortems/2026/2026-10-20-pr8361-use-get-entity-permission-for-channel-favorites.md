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
source: backfilled
---

# fix(favorites): use get_entity_permission for channel favorites

[#8361](https://github.com/macro-inc/macro/pull/8361), merged 2026-10-20.

## Symptom

_not recorded_

## Root cause

The `EntityBodyAccessLevelExtractor` (used by the favorites add endpoint) was calling `get_access_level` for all entity types. However, channel access checking has two different code paths:

1. **`get_access_level`** → calls `get_channel_access` → calls `check_user_channel_membership`
   - This only checks if the user is an explicit participant in `comms_channel_participants`
   - Returns `None` (no access) if user is not a participant

2. **`get_entity_permission`** → calls `get_channel_role`
   - Properly handles different channel types:
     - **Public channels**: non-participants default to Member
     - **Organization channels**: members of the org get Member access
     - **Team channels**: team members get ViewOnly access

The `ChannelAccessLevelExtractor` (used elsewhere for channel operations) correctly uses `get_entity_permission` with the user's `organization_id`. The favorites endpoint was the outlier.

## Fix

Fixes the "Failed to update favorites" error when trying to favorite channels like "money" that the user has access to through their organization membership, but is not an explicit participant in.

## How it was found

_not recorded_

## Prevention

- Code compiles with `SQLX_OFFLINE=true cargo check -p entity_access`
- Updated existing tests to reflect the new behavior (channels now use `get_entity_permission` instead of `get_access_level`)

## Prior art

_not recorded_
