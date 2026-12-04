---
pr: 10793
title: "fix(auth): ignore email capitalization when matching Google links"
date: 2026-11-14
area: "auth"
crates:
  - "authentication_service"
paths:
  - "services/authentication_service/AGENTS.md"
  - "services/authentication_service/src/api/internal/google_access_token.rs"
  - "services/authentication_service/src/api/internal/google_access_token/test.rs"
  - "services/authentication_service/src/api/internal/relocate_inbox_grant.rs"
  - "services/authentication_service/src/api/internal/remove_link.rs"
  - "services/authentication_service/src/api/internal/remove_link/test.rs"
  - "services/authentication_service/src/api/oauth2/account_link.rs"
  - "services/authentication_service/src/api/oauth2/account_link/test.rs"
severity: user-facing
source: backfilled
---

# fix(auth): ignore email capitalization when matching Google links

[#10793](https://github.com/macro-inc/macro/pull/10793), merged 2026-11-14.

## Symptom

_not recorded_

## Root cause

Google can return capitalized email addresses while Macro stores them in lowercase. Exact comparisons then miss an existing FusionAuth link, dropping fresh reconnect grants and preventing token lookup.

## Fix

- Match link email addresses without ASCII case sensitivity during grant replacement, token lookup, removal, and relocation.
- Preserve user and identity-provider scoping and distinguish different inboxes and aliases.
- Add regression coverage for reconnecting, retrieving the correct inbox token, and removing a link with mixed capitalization.

[Agent session](https://macro.com/app/agent/d6c004db-fadc-59fc-a278-7f1636a52943)

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
