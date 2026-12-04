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
source: backfilled
---

# fix(dev): serve local stacks through a single frontend origin

[#6705](https://github.com/macro-inc/macro/pull/6705), merged 2026-09-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Route local-stack APIs, WebSockets, AI editing, and telemetry through Vite with browser-origin HMR and Node-hosted WebSocket proxying.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/scripts/local-dev-server.integration.test.ts`
- `apps/web/scripts/local-dev-server.test.ts`

## Prior art

_not recorded_
