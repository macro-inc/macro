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
source: backfilled
---

# fix(agent_inmem): read the egress route off the advertised URL's base

[#6313](https://github.com/macro-inc/macro/pull/6313), merged 2026-09-09.

## Symptom

_not recorded_

## Root cause

Chasing *"why doesn't this agent session have Datadog?"* landed on a bug in the in-process egress client. This is that bug alone, off `main`, so it can go in without waiting on the extraction in #6308.

**The bug.** The harness advertises MCP servers as absolute URLs built on the egress proxy's public address, which in dev and prod is a path on the shared gateway: `https://dev-gateway.macro.com/agent-harness-egress/mcp/datadog`. Sandboxed and external harnesses dial that whole; the gateway strips its route prefix, so the egress router only ever reads `/mcp/datadog` off the request line.

The **in-memory** harness hands each request to `EgressServiceImpl` in process through a shared `Arc` — no gateway in between to strip anything — and still named the destination with `McpDestination::from_path(url.path())`, which wants a root-relative route. `/agent-harness-egress/mcp/datadog` matches nothing.

Result: `NotAnEgressUrl`, logged as a `warn!` and skipped. **Every** connected Pipedream app silently produced no tools. It looked like "Datadog is broken" only because Macro's own server is filtered out of the dial list and served natively, so it kept working.

## Fix

_not recorded_

## How it was found

_not recorded_

## Prevention

`agent_inmem` 50 pass, `agent_harness_service` 6 pass; `cargo clippy --all-targets` on both warning-clean; `just check` clean; `cargo run -p xtask -- deps --check` clean.

Four new tests cover the regression and its edges: a route under the proxy's path prefix addresses correctly (this is what was broken), a bare-host base URL (the local default) still works, a configured trailing slash does not hide the route, and a URL outside the base is refused before the service is called. The existing tests now run against a gateway-prefixed base rather than a bare host, which is what deployments actually configure.

Not verified: nothing has run against a live stack or in a browser. Local Rust tests ran with `SQLX_OFFLINE=true` because this machine's dev database is behind on migrations — no query in the change is new or edited, so nothing here depends on that cache being re-prepared.

## Prior art

_not recorded_
