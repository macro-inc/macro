---
pr: 340
title: "fix(auth): clockskew on jwt validation:"
date: 2025-11-25
area: "auth"
crates: []
paths:
  - "rust/cloud-storage/macro_auth/src/middleware/decode_jwt.rs"
severity: user-facing
source: backfilled
---

# fix(auth): clockskew on jwt validation:

[#340](https://github.com/macro-inc/macro/pull/340), merged 2025-11-25.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The rust `jsonwebtoken` crate sets a default leeway(clockskew) of 60 seconds.
Menawhile the nodejs `jsonwebtoken` crate sets a default leeway(clockskew) of 0 seconds.

This means that there is 60 seconds where rust thinks the token is valid, thus doesn't refresh it, but graphql rejects it.

This also explains why gab's websocket server is failing to connect because it's in node and has 0 clockskew.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
