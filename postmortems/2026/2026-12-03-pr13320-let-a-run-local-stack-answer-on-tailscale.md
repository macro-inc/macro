---
pr: 13320
title: "fix(local): let a run_local stack answer on Tailscale MagicDNS names"
date: 2026-12-03
area: "local"
crates:
  - "web"
paths:
  - "apps/web/scripts/local-dev-server.integration.test.ts"
  - "apps/web/scripts/local-dev-server.test.ts"
  - "apps/web/scripts/local-dev-server.ts"
  - "docs/development/running-locally.md"
  - "tooling/xtask/crates/xtask_local/src/local/proxy.rs"
severity: user-facing
source: backfilled
---

# fix(local): let a run_local stack answer on Tailscale MagicDNS names

[#13320](https://github.com/macro-inc/macro/pull/13320), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

Agents on a dev machine kept getting Vite's 403 "host not allowed" when sharing a `just run_local` stack through Tailscale Serve.

## Fix

The stack's dev server (`localDevServer`) now allows `.ts.net` hosts beside the machine's hostname, as the standalone HTTPS dev server (`devHttps`) already does.

## How it was found

_not recorded_

## Prevention

`bunx vitest run scripts/local-dev-server` (unit and integration; the integration test now sends a `*.ts.net` host and still expects 403 for an arbitrary host) and `just check`.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## Prior art

_not recorded_
