---
pr: 3597
title: "fix(auth): no-op on already-linked Google identity in /link/gmail callback"
date: 2026-05-27
area: "auth"
crates: []
paths:
  - "rust/cloud-storage/authentication_service/src/api/oauth2/google.rs"
  - "rust/cloud-storage/fusionauth/src/error.rs"
  - "rust/cloud-storage/fusionauth/src/identity_provider/link.rs"
severity: user-facing
source: backfilled
---

# fix(auth): no-op on already-linked Google identity in /link/gmail callback

[#3597](https://github.com/macro-inc/macro/pull/3597), merged 2026-05-27.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Hitting `POST /link/gmail` for a Google account that's already linked to the requesting FusionAuth user returned a generic 500 ("unable to link user an unknown error occurred") because FA responded with `[alreadyLinked]identityProviderUserId` and we mapped any non-200 to `FusionAuthClientError::Generic`. The link is already in the desired state, so it's a no-op for our purposes. This PR surfaces it as a typed `IdentityProviderLinkAlreadyExists` variant and falls through to `set_linked_email` + the original-URL redirect; `/email/init`'s idempotency check on `email_links(fusion_user_id, email, Gmail)` handles the downstream half.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
