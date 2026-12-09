---
pr: 6705
title: "fix(dev): serve local stacks through a single frontend origin"
date: 2026-09-21
area: "dev"
crates:
  - "web"
paths:
  - "apps/web/scripts/local-dev-server.integration.test.ts"
  - "apps/web/scripts/local-dev-server.test.ts"
  - "apps/web/scripts/local-dev-server.ts"
  - "apps/web/src/observability/browser.ts"
  - "apps/web/vite.base.ts"
  - "docs/RUNNING_LOCALLY.md"
  - "tooling/xtask/crates/xtask_local/src/local/frontend.rs"
  - "tooling/xtask/crates/xtask_local/src/local/frontend/test.rs"
  - "tooling/xtask/crates/xtask_local/src/local/proxy.rs"
  - "tooling/xtask/crates/xtask_local/src/local/proxy/test.rs"
severity: user-facing
source: enriched
---

# fix(dev): serve local stacks through a single frontend origin

[#6705](https://github.com/macro-inc/macro/pull/6705), merged 2026-09-21.

## Symptom

Remote access to a local development stack required reaching beyond the frontend origin, and proxied websocket upgrades hung under Bun.

## Root cause

The local dev setup gave the browser a separate backend address. Bun's Node HTTP compatibility did not handle the Vite websocket proxy path correctly.

## Fix

Vite proxies local APIs, WebSockets, editing, and telemetry through its browser origin, including relative trace URLs. The local frontend runner starts Vite under Node for websocket upgrades.

## How it was found

_not recorded_

## Prevention

`xtask_local/src/local/frontend/test.rs` checks same-origin frontend settings with an instance-specific backend target.

## Prior art

None found.
