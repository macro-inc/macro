---
pr: 211
title: "fix(connectors): keep direct vendor connections on connect-v2"
date: 2026-12-09
area: "connectors"
crates:
  - "connectors_core"
  - "connectors_outbound"
paths:
  - "crates/integrations/connectors/core/src/resolve.rs"
  - "crates/integrations/connectors/core/src/resolve/test/connect_v2.rs"
  - "crates/integrations/connectors/core/src/resolve/test/properties.rs"
  - "crates/integrations/connectors/core/src/service.rs"
  - "crates/integrations/connectors/outbound/src/fake/service_test/connect_v2.rs"
  - "docs/agent-guide/settings.md"
  - "postmortems/2026/2026-12-09-pr211-keep-direct-vendor-connections-on-connect-v2.md"
severity: user-facing
source: written
---

# fix(connectors): keep direct vendor connections on connect-v2

[#211](https://github.com/macro-inc/macro-internal/pull/211).

## Symptom

With the `connect-v2` flag on, a connection a user had made straight to an
overlaid app's own MCP server disappeared from their connections and its tools
stopped being offered to agents.

## Root cause

`resolve::identify` turned a native row at an overlay's address into that app
whatever the flag, and `counted_source` counts only the connector for an app
with the flag on, so the native row counted for nothing.

## Fix

`resolve::identify_under` reads the overlays only with the flag off. With it
on, such a row is a server added by URL, as it is when its overlay row is
deleted: it lists and its tools run, while connecting the app still goes to
the connector. Every caller in the service uses it.

## How it was found

Code reading while planning the flag rollout.

## Prevention

Resolver tests in `resolve/test/connect_v2.rs` and service tests in
`fake/service_test/connect_v2.rs` now fail if a flagged user's direct
connection is hidden, or if the app stops routing to the connector.

## Prior art

None found.
