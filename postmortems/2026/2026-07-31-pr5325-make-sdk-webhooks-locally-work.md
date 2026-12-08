---
pr: 5325
title: "fix: make sdk webhooks locally work"
date: 2026-07-31
area: "repo"
crates:
  - "sdk"
paths:
  - "infra/local/sdk-webhook-relay/Dockerfile"
  - "packages/sdk/justfile"
  - "packages/sdk/package.json"
  - "packages/sdk/scripts/webhook.ts"
  - "packages/sdk/src/local-portmap.ts"
  - "packages/sdk/src/utils/client.ts"
  - "tooling/xtask/crates/xtask_local/src/local/gen_compose.rs"
  - "tooling/xtask/crates/xtask_local/src/local/instance.rs"
  - "tooling/xtask/crates/xtask_local/src/local/instance/test.rs"
  - "tooling/xtask/crates/xtask_local/src/local/mod.rs"
  - "tooling/xtask/crates/xtask_local/src/local/portmap.rs"
  - "tooling/xtask/crates/xtask_local/src/local/sdk_webhook.rs"
  - "tooling/xtask/crates/xtask_local/src/local/stack.rs"
  - "tooling/xtask/crates/xtask_local/src/local/summary.rs"
severity: user-facing
source: enriched
---

# fix: make sdk webhooks locally work

[#5325](https://github.com/macro-inc/macro/pull/5325), merged 2026-07-31.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The local SDK webhook setup gains an SSH relay container and SDK recipes to configure and verify webhook forwarding. The local instance orchestration wires the relay into the stack.

## How it was found

_not recorded_

## Prevention

`tooling/xtask/crates/xtask_local/src/local/instance/test.rs` updates the local instance coverage for the relay.

## Prior art

None found.
