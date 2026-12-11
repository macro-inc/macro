---
pr: 671
title: "fix(auth): refuse an access-token cookie that can't be read"
date: 2026-12-10
area: "auth"
crates:
  - "macro_auth"
  - "macro_authorization"
paths:
  - "crates/platform/auth/macro_auth/AGENTS.md"
  - "crates/platform/auth/macro_auth/src/credential.rs"
  - "crates/platform/auth/macro_auth/src/credential/test.rs"
  - "crates/platform/auth/macro_authorization/inbound/src/axum/macro_authorization.rs"
  - "crates/platform/auth/macro_authorization/inbound/src/axum/test.rs"
  - "postmortems/2026/2026-12-10-pr671-refuse-an-access-token-cookie-that-can-t-be-read.md"
severity: user-facing
source: written
---

# fix(auth): refuse an access-token cookie that can't be read

[#671](https://github.com/macro-inc/macro-internal/pull/671).

## Symptom

A request whose access-token cookie had its name in another case, no `=`, or a
value that did not percent-decode was served as an anonymous caller on routes
that admit one (public documents, Soup), instead of being refused.

## Root cause

`macro_auth::credential::parse` read cookies with `split_parse_encoded(..).flatten()`
and an exact, case-sensitive name match, so unparseable pairs and other-case
names vanished, and `HeaderValue::to_str` skipped a whole Cookie header with any
non-visible-ASCII byte. A credential the parser could not read became
`CredentialKind::None`.

## Fix

Such a pair is now `CredentialKind::UnreadableCookie` (when no readable
access-token cookie is present), which `authorize_request` refuses 401. It is
ambient like the cookie, so explicit credentials still win. Cookie headers are
read lossily.

## How it was found

Code reading.

## Prevention

`credential/test.rs` covers each unreadable shape, precedence, and other cookie
names; `axum/test.rs::optional_rejects_a_junk_session_cookie` checks the
anonymous-admitting extractor refuses them, including an oversized one.

## Prior art

- macro-inc/macro#11122 (read the last access-token cookie): last
  of repeated cookies; same parser, left unparseable pairs dropped.
