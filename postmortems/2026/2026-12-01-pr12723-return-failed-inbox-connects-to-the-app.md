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
  - "apps/web/pipedream-connect.html"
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
source: backfilled
---

# fix(email): return failed inbox connects to the app

[#12723](https://github.com/macro-inc/macro/pull/12723), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

A Gmail or Outlook connect that failed after the provider's consent stopped on a page of the auth service's raw JSON error. On Outlook that was every failure of completing the link: permissions the organization withheld, an address already connected through another Microsoft account, an attempt that expired or was released while the callback ran, an outage. On Gmail it was an attempt released by a newer connect while its callback exchanged the code, which ended on a JSON 500. Consent screens that end without a code already came back to the app.

## Fix

Both callbacks now send the browser back to the page that started the connect, with an `email_link_error` the app already explains (`LinkFailure` in `oauth2.rs`):

| Failure | `email_link_error` | The app shows |
| --- | --- | --- |
| Attempt expired, already used, or released before or while the callback ran (both providers) | `expired` | **Account not connected** with **Connect again** |
| Outlook grant without the mailbox permissions | `admin_consent_required` | The admin approval dialog |
| Outlook address already connected through a different Microsoft account | `identity_conflict` (new) | The existing "connected through a different Microsoft account" toast |
| Anything else, including a failed Microsoft code exchange or a database error reading the attempt (both providers) | `failed` | The existing "Failed to connect your account" toast |

- `set_linked_google_grant` reports a vanished row as `RowNotFound`, the error the pending-link read already gives, so the Google callback can tell a released attempt from a failure.
- An Outlook code exchange that fails (Microsoft down, the code refused, no refresh token) is reported as `Unavailable` instead of `InvalidAttempt`, so it reads as "try again" rather than "expired". The attempt itself was claimed, so it did not expire.
- Only a link without a usable return URL, a state naming another user's attempt (403), and GitHub keep the error body. The browser no longer sees the internal error text of a failed Google link, and that text no longer carries the Google account's address.
- The app records the `failed` outcome, which it left untracked before.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/auth/EmailAuth.test.tsx`

## Prior art

_not recorded_
