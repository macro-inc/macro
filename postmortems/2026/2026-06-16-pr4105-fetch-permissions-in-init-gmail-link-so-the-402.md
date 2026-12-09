---
pr: 4105
title: "fix(auth): fetch permissions in init gmail link so the 402 gate works"
date: 2026-06-16
area: "auth"
crates: []
paths:
  - "rust/cloud-storage/authentication_service/src/api/link/gmail.rs"
severity: user-facing
source: enriched
---

# fix(auth): fetch permissions in init gmail link so the 402 gate works

[#4105](https://github.com/macro-inc/macro/pull/4105), merged 2026-06-16.

## Symptom

Paid users received HTTP 402 when trying to connect an email inbox.

## Root cause

The link route only decoded the JWT, leaving `UserContext.permissions` unset when `init_gmail_link_handler` checked professional access.

## Fix

Use the self-fetching `PermissionsExtractor` in `authentication_service/src/api/link/gmail.rs`. Check professional access against the resolved permissions.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
