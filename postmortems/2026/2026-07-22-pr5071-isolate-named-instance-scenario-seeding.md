---
pr: 5071
title: "fix(local): isolate named-instance scenario seeding"
date: 2026-07-22
area: "local"
crates:
  - "authentication_service"
  - "fusionauth"
  - "mcp_service"
paths:
  - ".github/workspace-dep-closures.json"
  - "Cargo.lock"
  - "crates/fusionauth/Cargo.toml"
  - "crates/fusionauth/src/lib.rs"
  - "crates/fusionauth/src/test.rs"
  - "justfile"
  - "services/authentication_service/src/config.rs"
  - "services/authentication_service/src/main.rs"
  - "services/mcp_service/src/config.rs"
  - "services/mcp_service/src/context.rs"
  - "tooling/seed_cli/README.md"
  - "tooling/seed_cli/src/main.rs"
  - "tooling/xtask/crates/xtask_local/src/local/cli.rs"
  - "tooling/xtask/crates/xtask_local/src/local/cli/test.rs"
  - "tooling/xtask/crates/xtask_local/src/local/local_env.rs"
  - "tooling/xtask/crates/xtask_local/src/local/local_env/test.rs"
  - "tooling/xtask/crates/xtask_local/src/local/proxy.rs"
  - "tooling/xtask/crates/xtask_local/src/local/proxy/test.rs"
  - "tooling/xtask/crates/xtask_local/src/local/seed_env.rs"
  - "tooling/xtask/crates/xtask_local/src/local/seed_env/test.rs"
  - "tooling/xtask/crates/xtask_local/src/local/validate.rs"
severity: user-facing
source: enriched
---

# fix(local): isolate named-instance scenario seeding

[#5071](https://github.com/macro-inc/macro/pull/5071), merged 2026-07-22.

## Symptom

Scenario seeding against a named local instance could target the wrong services or miss the local authentication tenant header.

## Root cause

Host-side seeding assumed default service endpoints, and local tenant header selection was inferred from the auth endpoint.

## Fix

Add a typed named-instance wrapper in `xtask_local` and use the selected instance's proxy for host-side sync and lexical traffic. Make `seed_cli` explicitly use local FusionAuth behavior and generate a separate browser-facing authorization URL.

## How it was found

_not recorded_

## Prevention

Add local client coverage in `crates/fusionauth/src/test.rs` and instance routing coverage in the `xtask_local/src/local/` test modules.

## Prior art

None found.
