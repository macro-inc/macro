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
source: enriched
---

# fix(email): bypass Redis cache for Gmail token on init endpoint

[#2120](https://github.com/macro-inc/macro/pull/2120), merged 2026-03-23.

## Symptom

Email initialization could reuse a cached Gmail access token.

## Root cause

`/email/init` used the standard Gmail token middleware, which allowed the token provider to read from Redis.

## Fix

Attach `attach_gmail_token_no_cache` to `/email/init`. Add `fetch_gmail_access_token_no_cache` in `gmail_token_provider.rs` to fetch from the auth service and write the fresh token back to Redis.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
