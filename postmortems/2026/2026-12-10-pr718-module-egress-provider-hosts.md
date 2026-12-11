---
pr: 718
title: "fix(code-execution): refuse load balancer names, Macro aliases and IP literals in module fetches"
date: 2026-12-10
area: "code-execution"
crates:
  - "code_execution_outbound"
paths:
  - "Cargo.lock"
  - "crates/ai/code_mode/code_execution/outbound/Cargo.toml"
  - "crates/ai/code_mode/code_execution/outbound/README.md"
  - "crates/ai/code_mode/code_execution/outbound/src/deno/module_egress.rs"
  - "crates/ai/code_mode/code_execution/outbound/src/deno/module_egress/test.rs"
  - "crates/ai/code_mode/code_execution/outbound/src/deno/test/module.rs"
  - "crates/workspace_hack/Cargo.toml"
severity: user-facing
source: written
---

# fix(code-execution): refuse load balancer names, Macro aliases and IP literals in module fetches

[#718](https://github.com/macro-inc/macro-internal/pull/718).

## Symptom

A code-execution module's `fetch` could reach Macro's own services without
naming a Macro host: by a load balancer's or CDN distribution's provider
name (`*.elb.amazonaws.com`, `*.cloudfront.net`), by a name of its own that
aliases one, or by an IP literal no listed Macro host resolved to at the time.

## Root cause

`module_egress.rs` refused Macro by name only for the hosts in
`ServiceUrls` (and names under them), and by address only for what those
hosts resolved to when the run started. A provider name reaches its owner's
balancer whatever host it is given, and a balancer's addresses change, so
neither check covered it. The resolver used `getaddrinfo`, which hides the
aliases an answer passes through, so a name aliasing a refused one looked
like any other host.

## Fix

The proxy refuses IP-literal URLs and any name under the provider domains
of Elastic Load Balancing, CloudFront and Global Accelerator. It resolves
with hickory (fully qualified, aliases kept), for Macro's hosts too, and
refuses an answer that passes through a Macro host or a name Macro's hosts
lead through; other sites' aliases to balancers and distributions stay
reachable. A connector layer checks each new connection's peer address
against the same rules before a request is sent; one it can't read fails.
A module's own name pointing straight at a balancer address Macro's hosts
didn't return in the last five minutes still passes: services must not
trust a caller by address alone.

## How it was found

Code reading of a release range.

## Prevention

`module_egress/test.rs` covers provider names in each form, aliases of
Macro hosts and of Macro's balancer and CDN names through the proxy (and
other sites' aliases reached), IP-literal refusal, the peer
check on a connector that reaches a refused address or reports none, and the system
resolver reporting the names it passed through. The Deno module tests
reach their stand-ins by name and expect literals refused.

## Prior art

None found (searched postmortems and history for module egress, SSRF,
rebinding, `public_address`, `AddressPolicy`).
