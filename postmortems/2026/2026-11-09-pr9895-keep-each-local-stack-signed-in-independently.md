---
pr: 9895
title: "fix(local): keep each local stack signed in independently"
date: 2026-11-09
area: "local"
crates:
  - "web"
paths:
  - ".agents/skills/local-preview/SKILL.md"
  - "Cargo.lock"
  - "apps/web/src/features/auth/useSsoLogin.test.ts"
  - "apps/web/src/features/auth/useSsoLogin.ts"
  - "apps/web/src/lib/core/constant/servers.test.ts"
  - "apps/web/src/lib/core/constant/servers.ts"
  - "apps/web/src/vite-env.d.ts"
  - "docs/agent-guide/login.md"
  - "docs/development/running-locally.md"
  - "tooling/seed_cli/README.md"
  - "tooling/seed_cli/justfile"
  - "tooling/seed_cli/src/config.rs"
  - "tooling/seed_cli/src/entity/scenario/apply.rs"
  - "tooling/xtask/crates/xtask_local/Cargo.toml"
  - "tooling/xtask/crates/xtask_local/src/local/frontend.rs"
  - "tooling/xtask/crates/xtask_local/src/local/frontend/bundle_cache/test.rs"
  - "tooling/xtask/crates/xtask_local/src/local/frontend/test.rs"
  - "tooling/xtask/crates/xtask_local/src/local/proxy.rs"
  - "tooling/xtask/crates/xtask_local/src/local/proxy/test.rs"
  - "tooling/xtask/crates/xtask_local/src/local/seed_env.rs"
  - "tooling/xtask/crates/xtask_local/src/local/seed_env/test.rs"
  - "tooling/xtask/crates/xtask_local/src/local/stack.rs"
  - "tooling/xtask/crates/xtask_local/src/local/stack/test.rs"
severity: user-facing
source: enriched
---

# fix(local): keep each local stack signed in independently

[#9895](https://github.com/macro-inc/macro/pull/9895), merged 2026-11-09.

## Symptom

Signing into one local stack could sign another out or cause it to respond as a user missing from its database.

## Root cause

Browsers shared cookies across ports on the same hostname, and local stack tokens used a shared signing secret.

## Fix

The local Caddy proxy namespaces cookies per instance while preserving the cookie names seen by services. The frontend selects local-proxy behavior for self-contained stacks.

## How it was found

_not recorded_

## Prevention

`tooling/xtask/crates/xtask_local/src/local/proxy/test.rs` covers proxy behavior, and the local stack tests cover instance setup.

## Prior art

None found.
