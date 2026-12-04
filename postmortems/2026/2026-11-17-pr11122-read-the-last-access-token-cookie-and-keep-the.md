---
pr: 11122
title: "fix(auth): read the last access-token cookie, and keep the extractor's old reading"
date: 2026-11-17
area: "auth"
crates:
  - "agent_correlation"
  - "decode_jwt"
  - "macro_auth"
paths:
  - "crates/agent_correlation/src/inbound/test.rs"
  - "crates/decode_jwt/src/test.rs"
  - "crates/macro_auth/AGENTS.md"
  - "crates/macro_auth/src/credential.rs"
  - "crates/macro_auth/src/credential/test.rs"
  - "crates/macro_auth/src/headers.rs"
severity: user-facing
source: backfilled
---

# fix(auth): read the last access-token cookie, and keep the extractor's old reading

[#11122](https://github.com/macro-inc/macro/pull/11122), merged 2026-11-17.

## Symptom

_not recorded_

## Root cause

#11062 introduced two regressions:
- **Repeated cookie picks the stale one.** A repeated access-token cookie, such as a domain-wide one beside a newer host-only one, authenticated with the *first*. Cookie jars have always kept the *last*, so a stale cookie could win.
- **`AccessTokenExtractor` got stricter than its readers expect.** It now refuses a non-bearer `Authorization` header beside the cookie, and a bearer beside another credential header. It is read by `DecodedJwt` routes, the auth service's refresh and logout, and cognition's chat-message stream.

## Fix

- **Last cookie.** `macro_auth::credential` authenticates a request whose only user token is its cookie with the last cookie, across one `Cookie` header or several. It also records `access_token_sources`: the first bearer and the last cookie. They are read before the query, so an unreadable query hides neither.
- **Extractor's old reading.** `AccessTokenExtractor` again reads only the first bearer, else the last cookie, as it did before #11062: no query, no other credential header, and a non-bearer `Authorization` falls through to the cookie. It still reads them from the shared parse, so decoding matches everywhere. The agent scope check still verifies every token the request carries, so reading a different one here gives nothing away.
- **Tests.**
  - `decode_jwt`: a non-bearer header beside a cookie, a repeated cookie, and a bearer beside a user-API-key or bot header. All three fail on main.
  - `macro_auth`: duplicate cookies and `access_token_sources`.
  - `agent_correlation`: `propagate` alone refusing tokens of different users.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
