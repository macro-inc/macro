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
source: enriched
---

# fix(local): let a run_local stack answer on Tailscale MagicDNS names

[#13320](https://github.com/macro-inc/macro/pull/13320), merged 2026-12-03.

## Symptom

The local stack's Vite server returned a host-not-allowed 403 when shared through Tailscale Serve.

## Root cause

In `apps/web/scripts/local-dev-server.ts`, `localDevServer` allowed only the configured local hostname and did not include the Tailscale host suffix used by the standalone dev server.

## Fix

Include the Tailscale suffix in the local stack's allowed hosts. Keep rejection for arbitrary hosts.

## How it was found

A reported failure reproduced in the Vite integration test.

## Prevention

Update `apps/web/scripts/local-dev-server.test.ts` and `local-dev-server.integration.test.ts` to cover allowed and rejected hosts.

## Prior art

None found.
