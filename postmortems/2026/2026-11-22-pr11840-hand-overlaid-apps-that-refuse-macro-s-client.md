---
pr: 11840
title: "fix(connectors): hand overlaid apps that refuse Macro's client back to Pipedream"
date: 2026-11-22
area: "connectors"
crates:
  - "connectors"
  - "macro_db_client"
paths:
  - "crates/connectors/src/outbound/overlays/test.rs"
  - "crates/macro_db_client/migrations/20261122192418_overlays_that_refuse_registration.sql"
severity: user-facing
source: enriched
---

# fix(connectors): hand overlaid apps that refuse Macro's client back to Pipedream

[#11840](https://github.com/macro-inc/macro/pull/11840), merged 2026-11-22.

## Symptom

Connecting Figma failed with HTTP 500, and existing connections through the catalog provider stopped counting.

## Root cause

The overlay routed the app to a native MCP server that refused the client's registration. The overlay took precedence over the existing catalog connection.

## Fix

The migration removes overlays for 71 providers found to reject the client. Those apps resolve through the catalog again after its cache refreshes.

## How it was found

Development connect requests returned 500 and the upstream registration returned 403. A broader provider check found the same class of refusal.

## Prevention

`connectors/src/outbound/overlays/test.rs` adds coverage for vendors that refuse native registration.

## Prior art

None found.
