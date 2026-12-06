---
pr: 8422
title: "fix(email): retry Gmail reads once with a fresh token after a 401"
date: 2026-10-22
area: "email"
crates:
  - "email_api_client"
paths:
  - "crates/email_api_client/AGENTS.md"
  - "crates/email_api_client/src/domain/service.rs"
  - "crates/email_api_client/src/domain/service/attachments.rs"
  - "crates/email_api_client/src/domain/service/labels.rs"
  - "crates/email_api_client/src/domain/service/messages.rs"
  - "crates/email_api_client/src/domain/service/sync.rs"
  - "crates/email_api_client/src/domain/service/test.rs"
  - "crates/email_api_client/src/domain/service/test_support.rs"
severity: user-facing
source: enriched
---

# fix(email): retry Gmail reads once with a fresh token after a 401

[#8422](https://github.com/macro-inc/macro/pull/8422), merged 2026-10-22.

## Symptom

Email sync reads could fail with provider authorization errors while still using a cached token.

## Root cause

The email API read path did not retry rejected cached credentials. The token source could only mark a revoked link after a fresh lookup.

## Fix

`email_api_client/src/domain/service.rs` routes link reads through `read_with_token`, which fetches a fresh token and retries once on `AuthRequired`. Writes keep their existing single-attempt path.

## How it was found

Production logs showed Gmail 401s across inbox sync and other read operations.

## Prevention

`crates/email_api_client/src/domain/service/test.rs` covers the read retry path, with supporting token behavior in `test_support.rs`.

## Prior art

- [#7898](https://github.com/macro-inc/macro/pull/7898): Addressed earlier errors from revoked email links.
