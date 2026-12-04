---
pr: 10592
title: "fix(email): send token-scope discovery to an overridable token-info URL"
date: 2026-11-13
area: "email"
crates:
  - "email_service"
  - "gmail_emulator"
  - "macro_service_urls"
paths:
  - ".agents/rules/config-and-service-urls.md"
  - "crates/gmail_emulator/AGENTS.md"
  - "crates/gmail_emulator/src/lib.rs"
  - "crates/macro_service_urls/src/lib.rs"
  - "crates/macro_service_urls/src/test.rs"
  - "services/email_service/AGENTS.md"
  - "services/email_service/src/composition/api.rs"
  - "services/email_service/src/outbound/inbox_connection/provider.rs"
  - "services/email_service/src/outbound/inbox_connection/provider/token_scopes.rs"
  - "services/email_service/src/outbound/inbox_connection/provider/token_scopes/test.rs"
severity: user-facing
source: backfilled
---

# fix(email): send token-scope discovery to an overridable token-info URL

[#10592](https://github.com/macro-inc/macro/pull/10592), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

`/email/init` asks Google's `oauth2/v3/tokeninfo` which scopes the new
mailbox's access token carries, from a URL hardcoded in
`token_scopes.rs`. It was the last fixed Google URL in `email_service`.
On a local stack that runs `crates/gmail_emulator` in Google's place,
the emulator's token still went to Google, which rejected it. Scope
discovery then found nothing, so a mailbox connected only through
Google sign-in recorded no calendar grant and got no calendar sync.
The emulator already serves `/oauth2/v3/tokeninfo`, and the local
stack already sets `OVERRIDE_GOOGLE_OAUTH_TOKEN_INFO_URL` to it (#10300),
but nothing read that variable.

## Fix

- `macro_service_urls`: `GoogleOauthTokenInfoUrl`, beside the other
  Google URLs typed for the emulator (`GmailApiUrl`, `GoogleOauthCertsUrl`,
  `GoogleOauthTokenUrl` and the rest).
  Google's URL in every environment; `OVERRIDE_GOOGLE_OAUTH_TOKEN_INFO_URL`
  is the only way to point elsewhere. Like the other third-party
  hosts, it is not part of the hand-copied service URL table.
- `email_service`: `GoogleConnectionProvider` holds the URL, resolved
  once in `composition/api.rs` at startup (an unreadable override fails
  startup), and `fetch_token_scopes` posts to it. The request is
  otherwise unchanged: the same static client with its 10 s timeout,
  form `access_token`, `error_for_status`, and the `scope` split.
- No `xtask_local` change: its emulator wiring already sets the
  override, so a local stack picks this up as is.
- Docs: the config rule, `gmail_emulator`'s list of overrides, and a
  gotcha in `email_service`'s guide on running it against the emulator.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
