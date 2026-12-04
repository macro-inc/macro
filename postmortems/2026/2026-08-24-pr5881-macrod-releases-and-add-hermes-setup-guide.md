---
pr: 5881
title: "Fix macrod releases and add Hermes setup guide"
date: 2026-08-24
area: "unknown"
crates:
  - "docs"
  - "web"
paths:
  - ".github/actions/setup-nix-dev-shell/action.yml"
  - ".github/workflows/build_agent_daemon_on_tag.yml"
  - "apps/docs/AI/bring-your-own.mdx"
  - "apps/docs/docs.json"
  - "apps/web/src/features/channel/Bots/BotAgentSection.tsx"
  - "nix/cloud-storage.nix"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/build_agent_daemon_on_tag.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/build_agent_daemon_on_tag/test.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/steps.rs"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/steps/test.rs"
severity: user-facing
source: backfilled
---

# Fix macrod releases and add Hermes setup guide

[#5881](https://github.com/macro-inc/macro/pull/5881), merged 2026-08-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- isolate Linux macrod builds in a minimal Nix shell and use the existing binary cache
- publish successful platform artifacts even if another target fails
- add a hosted, harness-agnostic ACP agent guide with macrod configuration and Cloudflare tunnel setup
- link the coding-agent bot creation UI directly to the hosted guide
- organize GitHub under Connections and self-hosted Agents under Integrations

## How it was found

_not recorded_

## Prevention

- `cargo test -p xtask_workflows`
- `cargo x workflows --check`
- `nix develop .#agent-daemon` tool availability check
- `bunx biome check src/features/channel/Bots/BotAgentSection.tsx`
- `mint broken-links` reached the docs tree; currently blocked by pre-existing parse errors in generated MCP pages

Full web typechecking is currently blocked by pre-existing missing `effect` and `@pierre/diffs` modules.

## Prior art

_not recorded_
