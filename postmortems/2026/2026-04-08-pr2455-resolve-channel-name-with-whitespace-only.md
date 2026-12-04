---
pr: 2455
title: "fix(channels): resolve channel name with whitespace only"
date: 2026-04-08
area: "channels"
crates: []
paths:
  - "rust/cloud-storage/comms/src/domain/models/channel_name.rs"
  - "rust/cloud-storage/comms/src/domain/models/channel_name/tests.rs"
severity: user-facing
source: enriched
---

# fix(channels): resolve channel name with whitespace only

[#2455](https://github.com/macro-inc/macro/pull/2455), merged 2026-04-08.

## Symptom

A private or direct-message channel could display a blank name when its name or the other participant's display name was whitespace.

## Root cause

In `rust/cloud-storage/comms/src/domain/models/channel_name.rs`, a present name was accepted without checking whether it contained any non-whitespace characters.

## Fix

`resolve_private_channel_name` ignores whitespace-only explicit names and uses its fallback. The direct-message display-name lookup also ignores whitespace-only names and uses the address local part.

## How it was found

_not recorded_

## Prevention

`rust/cloud-storage/comms/src/domain/models/channel_name/tests.rs` adds `test_resolve_direct_message_channel_name_whitespace_only_display_name`.

## Prior art

None found.
