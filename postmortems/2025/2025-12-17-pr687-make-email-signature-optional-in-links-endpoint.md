---
pr: 687
title: "fix(email-service): Make email signature optional in /links endpoint"
date: 2025-12-17
area: "email-service"
crates: []
paths:
  - "rust/cloud-storage/email_service/src/api/email/links/list.rs"
severity: user-facing
source: enriched
---

# fix(email-service): Make email signature optional in /links endpoint

[#687](https://github.com/macro-inc/macro/pull/687), merged 2025-12-17.

## Symptom

Listing connected email accounts was slow even for callers that did not need signatures.

## Root cause

`list_links_handler` in `email_service/src/api/email/links/list.rs` fetched an access token and made a provider signature call whenever a link existed.

## Fix

Added the optional `include_signature` query parameter. `list_links_handler` defaults it to false and skips the token and signature calls unless requested.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
