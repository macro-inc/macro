---
pr: 5707
title: "fix(auth): add in original url validation to oauth2 callback"
date: 2026-08-18
area: "auth"
crates:
  - "authentication_service"
paths:
  - "services/authentication_service/src/api/oauth2/mod.rs"
  - "services/authentication_service/src/api/oauth2/test.rs"
severity: user-facing
source: enriched
---

# fix(auth): add in original url validation to oauth2 callback

[#5707](https://github.com/macro-inc/macro/pull/5707), merged 2026-08-18.

## Symptom

The OAuth2 callback lacked validation of its return destination.

## Root cause

The callback accepted `original_url` without applying the destination allowlist used by the SSO path.

## Fix

Validate the decoded destination with the shared allowlist in `api/oauth2/mod.rs`. Reject malformed or disallowed destinations and redact the URL in diagnostic logging.

## How it was found

_not recorded_

## Prevention

Add return destination validation tests in `services/authentication_service/src/api/oauth2/test.rs`.

## Prior art

 [#5108](https://github.com/macro-inc/macro/pull/5108): Earlier addition of the shared return URL allowlist.
