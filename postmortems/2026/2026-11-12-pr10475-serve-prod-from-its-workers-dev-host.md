---
pr: 10475
title: "fix(mcp-chatgpt-worker): serve prod from its workers.dev host"
date: 2026-11-12
area: "mcp-chatgpt-worker"
crates:
  - "macro_service_urls"
  - "mcp-chatgpt-worker"
paths:
  - "crates/macro_service_urls/src/lib.rs"
  - "crates/macro_service_urls/src/test.rs"
  - "infra/packages/shared/src/service_urls.ts"
  - "services/mcp-chatgpt-worker/AGENTS.md"
  - "services/mcp-chatgpt-worker/wrangler.jsonc"
severity: user-facing
source: enriched
---

# fix(mcp-chatgpt-worker): serve prod from its workers.dev host

[#10475](https://github.com/macro-inc/macro/pull/10475), merged 2026-11-12.

## Symptom

The production MCP Worker could not attach its custom hostname during deployment.

## Root cause

The custom hostname was outside a Cloudflare-managed DNS zone.

## Fix

The Worker enables its `workers.dev` hostname for production. `macro_service_urls`, the shared infrastructure URL table, and `RESOURCE_URL` point at that host.

## How it was found

_not recorded_

## Prevention

`macro_service_urls/src/test.rs` updates the production URL expectation.

## Prior art

- [#10340](https://github.com/macro-inc/macro/pull/10340): Moved the development Worker onto its own `workers.dev` host.
