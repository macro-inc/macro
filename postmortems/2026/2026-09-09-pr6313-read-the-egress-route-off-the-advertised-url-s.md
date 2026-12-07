---
pr: 6313
title: "fix(agent_inmem): read the egress route off the advertised URL's base"
date: 2026-09-09
area: "agent_inmem"
crates:
  - "agent_harness_service"
  - "agent_inmem"
paths:
  - "Cargo.lock"
  - "crates/agent_inmem/Cargo.toml"
  - "crates/agent_inmem/src/outbound/egress_mcp.rs"
  - "crates/agent_inmem/src/outbound/egress_mcp/test.rs"
  - "services/agent_harness_service/src/main.rs"
severity: user-facing
source: enriched
---

# fix(agent_inmem): read the egress route off the advertised URL's base

[#6313](https://github.com/macro-inc/macro/pull/6313), merged 2026-09-09.

## Symptom

Connected applications could expose no tools in in-memory agent sessions, and the egress client logged `NotAnEgressUrl`.

## Root cause

The in-process client passed the advertised URL path directly to `McpDestination::from_path`, leaving in the gateway prefix that a regular proxied request had already removed.

## Fix

Pass the same configured egress base to `EgressMcpClient` and the provisioner. Strip that base before resolving the route, and reject URLs outside the configured base.

## How it was found

The missing tools were noticed while investigating an absent integration in an agent session.

## Prevention

Add cases for gateway-prefixed and bare-host bases, a trailing slash and rejection of unrelated URLs in `crates/agent_inmem/src/outbound/egress_mcp/test.rs`.

## Prior art

None found.
