---
pr: 4105
title: "fix(auth): fetch permissions in init gmail link so the 402 gate works"
date: 2026-06-16
area: "auth"
crates: []
paths:
  - "rust/cloud-storage/authentication_service/src/api/link/gmail.rs"
severity: user-facing
source: backfilled
---

# fix(auth): fetch permissions in init gmail link so the 402 gate works

[#4105](https://github.com/macro-inc/macro/pull/4105), merged 2026-06-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`POST /link/gmail` gated on `UserContext.permissions`, but the `/link` router only runs `decode_jwt` (permissions always `None`), so the professional check failed for everyone — paid users included. It now resolves permissions via the self-fetching `PermissionsExtractor`, so the 402 only fires for users that actually lack `read:professional_features`.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
