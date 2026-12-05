---
pr: 4206
title: "fix(channels): restore DM fallback names"
date: 2026-06-18
area: "channels"
crates: []
paths:
  - "rust/cloud-storage/channels/src/domain/list_service.rs"
  - "rust/cloud-storage/channels/src/domain/models.rs"
  - "rust/cloud-storage/channels/src/outbound/channel_name.rs"
  - "rust/cloud-storage/channels/src/outbound/pg_channels_repo.rs"
severity: user-facing
source: enriched
---

# fix(channels): restore DM fallback names

[#4206](https://github.com/macro-inc/macro/pull/4206), merged 2026-06-18.

## Symptom

Direct-message channels could lack the expected fallback participant name.

## Root cause

`resolve_channel_name` used an independent string-keyed lookup, and name resolution paths did not share the same fallback.

## Fix

Use `NameLookup` with parsed user IDs and share `fallback_user_name` across the list service and repository. The fallback derives the name from the email local part.

## How it was found

_not recorded_

## Prevention

Added `fallback_user_name_uses_email_local_part` in `channels/src/domain/models.rs`.

## Prior art

None found.
