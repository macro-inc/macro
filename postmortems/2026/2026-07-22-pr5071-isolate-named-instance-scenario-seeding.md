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
source: backfilled
---

# fix(local): isolate named-instance scenario seeding

[#5071](https://github.com/macro-inc/macro/pull/5071), merged 2026-07-22.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- add a typed `xtask_local seed-scenario --instance` wrapper, keeping the root just recipe to one-line delegation
- route host-side sync and lexical seed traffic through the selected instance's proxy
- make `seed_cli` explicitly construct a local FusionAuth client that sends the tenant header, without inferring service identity from named-instance ports
- separate FusionAuth's internal API URL from its browser-facing authorization URL, generating the latter from each local instance's host port

## How it was found

_not recorded_

## Prevention

- `cargo test -p fusionauth`
- `cargo test -p xtask_local`
- `DATABASE_URL=postgres://user:password@localhost:28000/macrodb cargo test -p seed_cli`
- `SQLX_OFFLINE=true cargo check -p authentication_service -p mcp_service`
- `just seed-scenario --instance 2508 status --file seed/scenarios/team-perms.json`

A worktree-derived default can build on the centralized instance resolver in a follow-up shared with `run_local`; this PR keeps explicit selection and avoids silently targeting a different stack.

## Prior art

_not recorded_
