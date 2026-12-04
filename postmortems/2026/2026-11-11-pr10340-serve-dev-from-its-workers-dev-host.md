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
source: enriched
---

# fix(mcp-chatgpt-worker): serve dev from its workers.dev host

[#10340](https://github.com/macro-inc/macro/pull/10340), merged 2026-11-11.

## Symptom

The development MCP Worker uploaded but failed to attach its custom domain.

## Root cause

Its development hostname was outside a DNS zone managed by the deploy platform.

## Fix

Serve development from the platform's Worker host and update `McpChatgptServiceUrl`, the infrastructure URL table, and the development OAuth resource URL. The resource and public host now agree.

## How it was found

The development deploy reported no zone for the custom domain.

## Prevention

Updated the development URL expectation in `macro_service_urls/src/test.rs`.

## Prior art

None found.
