---
pr: 2120
title: "fix(email): bypass Redis cache for Gmail token on init endpoint"
date: 2026-03-23
area: "email"
crates: []
paths:
  - "rust/cloud-storage/email/src/inbound/axum/axum_impls.rs"
  - "rust/cloud-storage/email/src/outbound/gmail_token_provider.rs"
  - "rust/cloud-storage/email_service/src/api/email/init.rs"
  - "rust/cloud-storage/email_service/src/api/email/mod.rs"
  - "rust/cloud-storage/email_service/src/api/middleware/gmail_token.rs"
  - "rust/cloud-storage/email_service/src/util/gmail/auth.rs"
severity: user-facing
source: backfilled
---

# fix(email): bypass Redis cache for Gmail token on init endpoint

[#2120](https://github.com/macro-inc/macro/pull/2120), merged 2026-03-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Adds a `fetch_gmail_access_token_no_cache` path that always fetches a fresh Gmail token from the auth service, skipping the Redis cache read but still writing the token back to the cache after fetching.
- Introduces a dedicated `attach_gmail_token_no_cache` middleware used only by the `/email/init` endpoint. All other endpoints continue using the existing cached middleware.
- Refactors `gmail_token_provider.rs` to extract shared helpers (`fetch_token_from_auth_service`, `cache_token_in_redis`) used by both the cached and no-cache flows.
- Adds `fetch_gmail_access_token_no_cache` to the `GmailTokenProvider` trait and its implementation.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
