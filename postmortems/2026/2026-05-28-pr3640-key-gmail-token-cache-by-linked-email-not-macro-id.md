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
source: enriched
---

# fix(auth): key gmail token cache by linked email, not macro_id

[#3640](https://github.com/macro-inc/macro/pull/3640), merged 2026-05-28.

## Symptom

Backfill for a second linked Gmail account could pull messages from the primary inbox.

## Root cause

The two links shared the same user IDs, while `TokenCacheKey` and the authentication lookup used the Macro user ID to select the mailbox.

## Fix

Use the actual linked address in `email_utils/src/token_cache_key.rs` and in the internal `google_access_token.rs` lookup. Thread it through token retrieval and cache invalidation in the email service.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
