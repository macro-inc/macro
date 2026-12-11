---
pr: 663
title: "fix(mcp): count each caller's sign-in codes and serve the broker once"
date: 2026-12-10
area: "mcp"
crates:
  - "mcp_auth_proxy"
  - "agent_harness_service"
paths:
  - "services/agent_harness_service/src/public_mcp.rs"
  - "services/mcp_auth_proxy_service/AGENTS.md"
  - "services/mcp_auth_proxy_service/Cargo.toml"
  - "services/mcp_auth_proxy_service/README.md"
  - "services/mcp_auth_proxy_service/src/domain.rs"
  - "services/mcp_auth_proxy_service/src/domain/ports.rs"
  - "services/mcp_auth_proxy_service/src/domain/service.rs"
  - "services/mcp_auth_proxy_service/src/domain/service/test.rs"
  - "services/mcp_auth_proxy_service/src/domain/sign_in_budgets.rs"
  - "services/mcp_auth_proxy_service/src/domain/sign_in_budgets/test.rs"
  - "services/mcp_auth_proxy_service/src/inbound/axum_router.rs"
  - "services/mcp_auth_proxy_service/src/inbound/axum_router/test.rs"
  - "services/mcp_auth_proxy_service/src/outbound.rs"
  - "services/mcp_auth_proxy_service/src/outbound/sign_in_budgets.rs"
  - "services/mcp_auth_proxy_service/src/outbound/sign_in_budgets/test.rs"
  - "services/mcp_auth_proxy_service/src/test_support.rs"
severity: user-facing
source: written
---

# fix(mcp): count each caller's sign-in codes and serve the broker once

[#663](https://github.com/macro-inc/macro-internal/pull/663).

## Symptom

Through the MCP broker's email form, one caller could have sign-in codes sent
to any number of addresses, and so create an unverified account for each, with
no limit that counted the caller. Each broker endpoint also answered on two
paths, at the root and under `/mcp`, so a rule in front of one path missed the
other.

## Root cause

The form asks the authentication service for a code server to server
(`outbound/email_sign_in.rs`). That service and the edge in front of it see the
broker's own address, and their limits count only the address a code goes to.
The broker counted nothing itself. Separately, `mcp_router_with_oauth` passed
the whole broker to `mount_at_root_and_prefix`, which discovery metadata and
the MCP transport need, though the metadata names the broker's endpoints under
the public URL alone.

## Fix

Before it asks for a code, the broker spends from budgets every replica shares
(`domain/sign_in_budgets.rs`, counted in Redis by
`outbound/sign_in_budgets.rs`): 5 per caller network in 10 minutes, 20 a day,
and 3 per pending flow. The caller is the address the load balancer appends to
`X-Forwarded-For`; an IPv6 caller counts by its /64, and a request with
more than one `X-Forwarded-For` line counts with every caller of unknown
network, so a caller cannot name its own. A request the budgets refuse, or
cannot count, sends no code. The broker's endpoints are now served
only under the public URL's path. Discovery and the transport stay on both
mounts.

## How it was found

A security review of the MCP sign-in broker.

## Prevention

`axum_router/test.rs` drives the form over HTTP: a fourth code in one flow and
a sixth from one network (through new flows, a spoofed `X-Forwarded-For` entry
or extra line, or a new IPv6 address in the same /64) send nothing, and an
uncounted request sends nothing. `broker_routes_are_served_only_under_the_public_url`
fails if a broker route on the other mount answers differently from a path
nothing serves, and `discovery_names_the_endpoints_the_broker_serves` fails if
the metadata names a path the router does not serve, with or without a
trailing slash on the public URL.

## Prior art

- [#14906](https://github.com/macro-inc/macro/pull/14906) postmortems/2026/2026-12-08-pr14906-count-and-check-login-codes-under-one-address.md: the authentication service's per-address code limit. It counts the address, never the caller, and the broker's requests all come from one address, so it could not limit the broker's callers. Like it, the broker counts first and refuses when the count fails.
- [#9874](https://github.com/macro-inc/macro/pull/9874) added the broker's email form without a count of its own, relying on the authentication service's limits.
- [#6249](https://github.com/macro-inc/macro/pull/6249) added `mount_at_root_and_prefix` to serve the router behind the gateway's `/mcp` prefix. Before it only the discovery routes had `/mcp` copies; it mounted every broker endpoint twice.
- [#8987](https://github.com/macro-inc/macro/pull/8987) postmortems/2026/2026-10-29-pr8987-withhold-the-mcp-client-s-origin-from-fusionauth.md: an earlier fix to the broker's authorize redirect; unrelated cause.
