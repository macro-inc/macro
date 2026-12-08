---
pr: 12723
title: "fix(email): return failed inbox connects to the app"
date: 2026-12-01
area: "email"
crates:
  - "authentication_service"
  - "macro_db_client"
  - "web"
paths:
  - "apps/web/inbox-link-return.html"
  - "apps/web/src/features/auth/EmailAuth.test.tsx"
  - "apps/web/src/features/auth/EmailAuth.tsx"
  - "crates/macro_db_client/src/in_progress_user_link.rs"
  - "crates/macro_db_client/src/in_progress_user_link/test.rs"
  - "docs/agent-guide/login.md"
  - "services/authentication_service/AGENTS.md"
  - "services/authentication_service/src/api/oauth2.rs"
  - "services/authentication_service/src/api/oauth2/google.rs"
  - "services/authentication_service/src/api/oauth2/google/test.rs"
  - "services/authentication_service/src/api/oauth2/microsoft.rs"
  - "services/authentication_service/src/api/oauth2/microsoft/test.rs"
  - "services/authentication_service/src/api/oauth2/test.rs"
  - "services/authentication_service/src/outbound/microsoft.rs"
severity: user-facing
source: "written"
---

# fix(email): return failed inbox connects to the app

Historical record: the hosted connector provider discussed here has since been
removed. The linked PR preserves the original source paths and implementation.

[#12723](https://github.com/macro-inc/macro/pull/12723), merged 2026-12-01.

## Symptom

A failed Gmail or Outlook connection could leave the browser on a raw authentication-service error page after consent.

## Root cause

Some failure paths in the OAuth callbacks responded with JSON instead of using the existing app return URL and link error mapping.

## Fix

Return failed connection callbacks to the initiating view with a typed `email_link_error`. Let the Google callback distinguish a released attempt via `RowNotFound` and record the failure in `EmailAuth.tsx`.

## How it was found

_not recorded_

## Prevention

Update Google and Microsoft callback tests, the released-attempt repository test, and `EmailAuth.test.tsx` for the app return flow.

## Prior art

None found.
