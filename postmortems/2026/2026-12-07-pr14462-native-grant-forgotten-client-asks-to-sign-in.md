---
pr: 14462
title: "fix(connectors): a native grant whose client the vendor forgot asks its owner to sign in again"
date: "2026-12-07"
area: "connectors"
crates:
  - "connectors_outbound"
paths:
  - "crates/integrations/connectors/outbound/src/native/server_access.rs"
  - "crates/integrations/connectors/outbound/src/native/server_access/test.rs"
  - "crates/integrations/connectors/outbound/src/native/source.rs"
severity: user-facing
source: written
---

# fix(connectors): a native grant whose client the vendor forgot asks its owner to sign in again

[#14462](https://github.com/macro-inc/macro/pull/14462), not yet merged.

## Symptom

A Linear MCP server added by URL failed on every agent call in prod, most days since 2026-11-11, with `invalid_client: Client not found` on token refresh. The owner was never asked to reconnect, and the `oauth-client-credentials-rejected` monitor fired.

## Root cause

The vendor dropped the dynamically registered client the grant was made with. rmcp 3.9's `refresh_token` maps only `invalid_grant` to `TokenRefreshRejected` and returns every other refusal as `TokenRefreshFailed`, which it treats as transient. `server_access` and the native dial path mapped only `AuthorizationRequired` to `NeedsReauth`, so the dead grant stayed connected and errored forever.

## Fix

`needs_reauthorization` reads `invalid_client` and `unauthorized_client` refresh refusals as needing the owner to sign in again; both the proxy and dial paths use it. Signing in registers a fresh client.

## How it was found

The prod `oauth-client-credentials-rejected` monitor, then agent-harness-service error logs grouped by server.

## Prevention

Unit tests of `needs_reauthorization` with Linear's exact refusal and with transient failures that must stay errors.

## Prior art

2026-10-11-pr7898 and 2026-11-19-pr11472: the same idea for Gmail links and mailboxes whose grant was revoked, in other crates.
