---
pr: 4682
title: "fix(auth): fire first-inbox provisioning from the SSO redirect, not the direct-OAuth login"
date: 2026-07-09
area: "auth"
crates: []
paths:
  - "rust/cloud-storage/authentication_service/src/api/link/gmail.rs"
  - "rust/cloud-storage/authentication_service/src/api/oauth/oauth_redirect.rs"
  - "rust/cloud-storage/authentication_service/src/api/oauth2/login.rs"
  - "rust/cloud-storage/authentication_service/src/api/utils.rs"
  - "rust/cloud-storage/email/src/outbound/gmail_token_provider.rs"
  - "rust/cloud-storage/email_service/src/api/email/init.rs"
severity: user-facing
source: backfilled
---

# fix(auth): fire first-inbox provisioning from the SSO redirect, not the direct-OAuth login

[#4682](https://github.com/macro-inc/macro/pull/4682), merged 2026-07-09.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

#4617 placed the first-inbox provisioning spawn in `oauth2/login.rs`, the direct-OAuth callback that standard SSO logins never traverse — they complete through `oauth/oauth_redirect.rs` (FusionAuth-managed), so the trigger never fired for real Google logins (caught testing on dev with the original macro-2092 repro account). The spawn now fires from the SSO redirect handler, ungated: the email service arbitrates via the typed init outcomes, so non-Gmail logins are quiet no-ops. Since init now runs on every login, the log chain is declassified accordingly: the token-provider `instrument(err)` events drop to debug and the init handler classifies its own result inside the span (error for 5xx, warn for rate limits, debug for expected 400s) instead of error-logging every AlreadyInitialized/NoGmailGrant.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
