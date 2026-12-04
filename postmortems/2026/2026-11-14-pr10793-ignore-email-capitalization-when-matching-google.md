---
pr: 10793
title: "fix(auth): ignore email capitalization when matching Google links"
date: 2026-11-14
area: "auth"
crates:
  - "authentication_service"
paths:
  - "services/authentication_service/AGENTS.md"
  - "services/authentication_service/src/api/internal/google_access_token.rs"
  - "services/authentication_service/src/api/internal/google_access_token/test.rs"
  - "services/authentication_service/src/api/internal/relocate_inbox_grant.rs"
  - "services/authentication_service/src/api/internal/remove_link.rs"
  - "services/authentication_service/src/api/internal/remove_link/test.rs"
  - "services/authentication_service/src/api/oauth2/account_link.rs"
  - "services/authentication_service/src/api/oauth2/account_link/test.rs"
severity: user-facing
source: enriched
---

# fix(auth): ignore email capitalization when matching Google links

[#10793](https://github.com/macro-inc/macro/pull/10793), merged 2026-11-14.

## Symptom

A mixed-case Google address could prevent reconnecting an inbox or retrieving its token.

## Root cause

Google link display names preserved capitalization, while Macro stored lowercase addresses and the link lookup used exact matching.

## Fix

The authentication service compares link addresses with ASCII case folding during grant replacement, lookup, removal, and relocation. It retains user and provider scoping.

## How it was found

_not recorded_

## Prevention

`services/authentication_service/src/api/internal/google_access_token/test.rs`, `internal/remove_link/test.rs`, and `oauth2/account_link/test.rs` cover mixed-case lookup, removal, and reconnection.

## Prior art

None found.
