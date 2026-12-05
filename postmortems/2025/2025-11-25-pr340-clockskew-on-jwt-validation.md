---
pr: 340
title: "fix(auth): clockskew on jwt validation:"
date: 2025-11-25
area: "auth"
crates: []
paths:
  - "rust/cloud-storage/macro_auth/src/middleware/decode_jwt.rs"
severity: user-facing
source: enriched
---

# fix(auth): clockskew on jwt validation:

[#340](https://github.com/macro-inc/macro/pull/340), merged 2025-11-25.

## Symptom

GraphQL requests and WebSocket connections could reject expired tokens that the Rust middleware still accepted.

## Root cause

The Rust validation default in `decode_jwt.rs` allowed 60 seconds of leeway after expiry. The Node validators used zero leeway, and the Rust path did not refresh tokens it still accepted.

## Fix

Set `Validation::leeway` to zero in `decode_jwt.rs`. Set `reject_tokens_expiring_in_less_than` to 60 seconds so the Rust path can refresh a token ahead of expiry.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
