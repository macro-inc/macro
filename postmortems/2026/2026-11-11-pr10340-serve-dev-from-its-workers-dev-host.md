---
pr: 10340
title: "fix(mcp-chatgpt-worker): serve dev from its workers.dev host"
date: 2026-11-11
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

# fix(mcp-chatgpt-worker): serve dev from its workers.dev host

[#10340](https://github.com/macro-inc/macro/pull/10340), merged 2026-11-11.

## Symptom

_not recorded_

## Root cause

The dev deploy of the ChatGPT MCP Worker uploaded, but could not attach the `mcp-chatgpt.dev.macro.com` custom domain: macro.com's DNS is not a Cloudflare zone, so wrangler finds no zone for it.

## Fix

- Dev serves from `mcp-chatgpt-worker-dev.macroverse.workers.dev` (`workers_dev: true`), like the sync service.
- `McpChatgptServiceUrl` (Rust and the infra table) and the dev `RESOURCE_URL` follow, so the dev OAuth broker issues Macro API tokens for the new `/mcp` resource once the harness redeploys from main.
- Prod is unchanged.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
