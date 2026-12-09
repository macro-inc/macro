---
pr: 218
title: "fix(connector_client): log the connector's error_description and error_uri"
date: 2026-12-09
area: "connector_client"
crates:
  - "connector_client"
paths:
  - "crates/integrations/connector_client/src/client.rs"
  - "crates/integrations/connector_client/src/client/test.rs"
  - "crates/integrations/connector_client/src/wire.rs"
  - "crates/integrations/connector_client/AGENTS.md"
  - "postmortems/2026/2026-12-09-pr218-log-connector-error-description-and-uri.md"
severity: internal
source: written
---

# fix(connector_client): log the connector's error_description and error_uri

[#218](https://github.com/macro-inc/macro-internal/pull/218).

## Symptom

When the connector service refused an OAuth request (a pushed authorization
request, token, revoke or Grant Management call), Macro's log said only
`the connector refused, status: 400, error: InvalidRequest`, so the cause (for
example an unregistered `redirect_uri`) couldn't be found from Macro's side.

## Root cause

`oauth_error` in `connector_client/src/client.rs` parsed the RFC 6749 §5.2
body but logged only `error`; `OAuthErrorBody` documented
`error_description` as "never logged" and had no `error_uri`. A marked proxy
answer (`connector-error` header) with a readable body was turned into an
error without any log.

## Fix

The refusal log now carries `error`, `error_description` and `error_uri`, and
a marked proxy answer logs its kind (and an `invalid` answer its message).
Connector-written text goes through `loggable`: control characters dropped,
cut to 300 characters. Error values and their `Display` are unchanged.

## How it was found

A local run of the Connect cutover, whose connector refused a request; the
harness log showed only the code.

## Prevention

Tests with a stand-in connector answering 400 with all three fields assert the
log carries them and carries no client assertion, DPoP proof, code, verifier,
state or request body. The crate's `AGENTS.md` states what a refusal logs.

## Prior art

None found.
