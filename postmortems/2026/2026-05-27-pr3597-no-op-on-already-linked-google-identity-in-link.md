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
source: enriched
---

# fix(auth): no-op on already-linked Google identity in /link/gmail callback

[#3597](https://github.com/macro-inc/macro/pull/3597), merged 2026-05-27.

## Symptom

Linking a Gmail identity already linked to the same account returned a generic HTTP 500.

## Root cause

The FusionAuth client treated the provider's already-linked response as a generic failure, and `link_user` propagated it.

## Fix

Map the response to `IdentityProviderLinkAlreadyExists` and treat it as success in `rust/cloud-storage/authentication_service/src/api/oauth2/google.rs`. Continue through linked-email setup and the original redirect.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
