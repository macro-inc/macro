---
pr: 5787
title: "fix(agent_harness): embed ensure_ready.sh in nix deploy sources"
date: 2026-08-20
area: "agent_harness"
crates:
  - "agent_harness"
paths:
  - "crates/agent_harness/src/outbound/provision.rs"
  - "nix/cloud-storage.nix"
severity: user-facing
source: enriched
---

# fix(agent_harness): embed ensure_ready.sh in nix deploy sources

[#5787](https://github.com/macro-inc/macro/pull/5787), merged 2026-08-20.

## Symptom

The Nix deploy build for the agent harness failed to compile because its readiness script was absent.

## Root cause

`nix/cloud-storage.nix` filtered out shell scripts, including the file embedded by `include_str!` in `provision.rs`.

## Fix

Include `.sh` files in the Nix asset filter. Resolve the embedded script from `CARGO_MANIFEST_DIR` so the crate can find it in the filtered tree.

## How it was found

The deploy derivation reported the missing embedded script during compilation.

## Prevention

No new regression test added.

## Prior art

None found.
