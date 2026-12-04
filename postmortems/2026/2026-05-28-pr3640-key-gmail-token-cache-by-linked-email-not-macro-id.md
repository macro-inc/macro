---
pr: 3640
title: "fix(auth): key gmail token cache by linked email, not macro_id"
date: 2026-05-28
area: "auth"
crates: []
paths:
  - "rust/cloud-storage/authentication_service/src/api/internal/google_access_token.rs"
  - "rust/cloud-storage/authentication_service_client/src/google_access_token.rs"
  - "rust/cloud-storage/email/src/outbound/gmail_token_provider.rs"
  - "rust/cloud-storage/email_service/src/api/email/init.rs"
  - "rust/cloud-storage/email_service/src/pubsub/link_manager/process.rs"
  - "rust/cloud-storage/email_service/src/util/gmail/auth.rs"
  - "rust/cloud-storage/email_utils/src/token_cache_key.rs"
severity: user-facing
source: backfilled
---

# fix(auth): key gmail token cache by linked email, not macro_id

[#3640](https://github.com/macro-inc/macro/pull/3640), merged 2026-05-28.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

When a macro user links a second Gmail, both `email_links` rows share the same `fusionauth_user_id` and `macro_id` — they only differ in `email_address`. The `TokenCacheKey` was discriminating on `macro_id`, so the auth service always resolved to the primary inbox's IdP link and backfill for the secondary link pulled the primary mailbox. Switch the discriminator to `link.email_address` end-to-end (token-cache key, redis key, auth-service `/internal/google_access_token` query param).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
