---
pr: 309
title: "fix(firecracker-host): clamp forwarded guest TCP MSS to route MTU"
date: 2026-12-08
area: "firecracker-host"
crates:
  - "firecracker_host_service"
paths:
  - "docs/architecture/firecracker-computers.md"
  - "nix/hosts/_nixos/firecracker-host-test.nix"
  - "services/firecracker_host_service/src/outbound/network.rs"
  - "services/firecracker_host_service/src/outbound/network/test.rs"
severity: user-facing
source: written
---

# fix(firecracker-host): clamp forwarded guest TCP MSS to route MTU

[#309](https://github.com/macro-inc/macro-internal/pull/309).

## Symptom

Outbound HTTPS connections from Firecracker guests to servers with multi-packet TLS certificate chains stalled after `ClientHello` until the 30-second client timeout, blocking guest enrollment and claims on hosts behind a 1460-byte VPC MTU.

## Root cause

Guest interfaces and per-slot `tap0`/veth pairs default to a 1500-byte MTU, so guests advertised TCP MSS 1460 in `SYN`. `Network::root_tables()` in `services/firecracker_host_service/src/outbound/network.rs` did not clamp TCP MSS on forwarded guest traffic, so remote peers sent 1500-byte segments that exceeded the host uplink's 1460-byte MTU and hung whenever upstream firewalls dropped ICMP Fragmentation Needed.

## Fix

Added a `forward_mss` chain (`type filter hook forward priority mangle; policy accept;`) to `table inet {prefix}` in `Network::root_tables()` clamping `tcp option maxseg size set rt mtu` on `tcp flags syn / syn,rst` for both `iifname "{veths}"` and `oifname "{veths}"`. Both rules stay scoped to the agent's own guest veths, adapt automatically to any lower-MTU uplink or tunnel route, and apply on agent restart without remaking slots or invalidating golden snapshots.

## How it was found

Investigating stalled guest claims and HTTPS timeouts from guest network namespaces on a bare-metal host with a 1460-byte uplink MTU; adding the live nftables forward mangle MSS-clamping rule reduced guest HTTPS latency from timeout to ~100 ms.

## Prevention

Added `guest_veth_tcp_mss_is_clamped_to_route_mtu_in_both_directions` in `services/firecracker_host_service/src/outbound/network/test.rs` and a live ruleset assertion in `nix/hosts/_nixos/firecracker-host-test.nix`.

## Prior art

None found (searched `postmortems/`, git history of `network.rs`/`gcp.nix`, and merged fix PRs for `firecracker`, `mtu`, `mss`, `nftables`, `maxseg`).
