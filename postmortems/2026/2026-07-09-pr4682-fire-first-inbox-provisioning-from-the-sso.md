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
source: enriched
---

# fix(auth): fire first-inbox provisioning from the SSO redirect, not the direct-OAuth login

[#4682](https://github.com/macro-inc/macro/pull/4682), merged 2026-07-09.

## Symptom

Standard SSO login did not trigger primary inbox provisioning.

## Root cause

The provisioning spawn was inside `oauth2/login.rs`, while standard SSO completed via `oauth/oauth_redirect.rs`.

## Fix

Move the spawn helper into the auth API utilities and call it from the SSO redirect as well. Let the email service classify provisioning outcomes and lower logging for expected skipped outcomes.

## How it was found

The PR body reports reproducing the missing provisioning in a development SSO login.

## Prevention

No new regression test added.

## Prior art

- [#4617](https://github.com/macro-inc/macro/pull/4617): Added the provisioning trigger to the direct OAuth callback.
