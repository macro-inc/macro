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
source: backfilled
---

# fix(mcp-chatgpt-worker): serve prod from its workers.dev host

[#10475](https://github.com/macro-inc/macro/pull/10475), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

macro.com's DNS is not a Cloudflare zone, so wrangler cannot attach the `mcp-chatgpt.macro.com` custom domain to the prod Worker. Prod should serve now from the Worker's own host, as dev does since #10340.

## Fix

- Prod serves from `mcp-chatgpt-worker.macroverse.workers.dev` (`workers_dev: true`).
- `McpChatgptServiceUrl` (Rust and the infra table) and the prod `RESOURCE_URL` follow. Until the harness ships this, the prod broker issues this resource ordinary access tokens, which the Worker accepts.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
